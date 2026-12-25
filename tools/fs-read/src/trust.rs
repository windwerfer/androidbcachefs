// SPDX-License-Identifier: GPL-2.0-only
//! Whether one file or folder can be trusted (docs/agents/plan-damage.md, D2). [`Damage`] says
//! that something on the disk is wrong; this says whose answers it can touch, without reading any
//! data: the btree nodes on the way to the inode and to what hangs on it, then the extents against
//! what the inode says of them. Which nodes count, and why: docs/agents/choices.md, 2026-12-23.
//!
//! [`Damage`]: crate::Damage

use std::ffi::{OsStr, OsString};
use std::ops::{ControlFlow, Range};
use std::sync::atomic::Ordering::Relaxed;

use bcachefs_kernel::btree::bkey::prelude::*;
use bcachefs_kernel::btree::bkey::{BkeyI, BkeySC, POS_MIN, SPOS_MAX, pos, spos};
use bcachefs_kernel::btree::iter::{BtreeIter, BtreeIterFlags, BtreeNodeIter};
use bcachefs_kernel::btree_trans;
use bcachefs_kernel::data::extents::{Allocation, BkeyVExtents};
use bcachefs_kernel::data::ptrs::{BkeyVPtrs, BtreePtrs};
use bcachefs_kernel::data::reflink::Indirect;
use bcachefs_kernel::data::reflink_format::ReflinkP;
use bcachefs_kernel::errcode::{BchError, Errcode};
use bcachefs_kernel::format::{BTREE_MAX_DEPTH, Bpos, Btree, Error as LostData};
use bcachefs_kernel::fs::{Fs, FsFlag};
use bcachefs_kernel::posix::dirent::{self, Dirent, DirentTarget};
use bcachefs_kernel::posix::inode::{self, InodeUnpacked};
use bcachefs_kernel::posix::inode_format::InodeFlags;
use bcachefs_kernel::posix::logged_ops_format::{
    LoggedOpFinsert, LoggedOpFinsertState, LoggedOpTruncate, LoggedOpsInum,
};
use bcachefs_kernel::posix::namei;
use bcachefs_kernel::snapshots::format::Subvolume;
use bcachefs_kernel::snapshots::snapshot::{SnapshotIdState, is_ancestor};
use bcachefs_kernel::snapshots::subvolume;
use bcachefs_kernel::util::errno::Errno;

use crate::damage::{Origin, Sign, btree_name, says_node_unreadable, worse};
use crate::{Cause, Error, Result, SECTOR_BYTES, SubvolInum, Volume};

/// What is wrong with an answer. The later one wins if several are true.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum DoubtKind {
    /// Something on the way could not be read: a cable, an unplugged device or a bad sector.
    /// Neither sound nor damaged as far as is known.
    Unread,
    /// It looks whole, but a btree node on the way to it, or the journal, failed its checksum and
    /// has no good copy; or a key of it is of a snapshot that there is not.
    Unverified,
    /// Something of it is missing or wrong.
    Damaged,
}

/// Why a file or folder cannot be trusted. Two of them are combined by [`Doubt::worst`] only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Doubt {
    pub kind: DoubtKind,
    /// The first thing found of that kind, for the log.
    pub why: String,
    /// Not all of the way could be checked, whatever @kind is: something on it could not be read, or what
    /// failed its checks may have lost a part of the data, which then reads as zeroes, and the inode's sum of
    /// sectors would not tell it.
    pub unchecked: bool,
}

impl Doubt {
    pub fn new(kind: DoubtKind, why: impl Into<String>) -> Doubt {
        Doubt {
            kind,
            why: why.into(),
            unchecked: kind == DoubtKind::Unread,
        }
    }

    /// The worse of two, unchecked if either is.
    pub fn worst(a: Option<Doubt>, b: Option<Doubt>) -> Option<Doubt> {
        let (Some(a), Some(b)) = (&a, &b) else {
            return a.or(b);
        };
        let worse = if (b.kind, &b.why) > (a.kind, &a.why) {
            b
        } else {
            a
        };
        Some(Doubt {
            unchecked: a.unchecked || b.unchecked,
            ..worse.clone()
        })
    }
}

/// @doubt added to what was @found. Of one kind the first stays; that something is unchecked always does.
fn add_to(found: &mut Option<Doubt>, doubt: Doubt) {
    match found {
        Some(found) if found.kind >= doubt.kind => found.unchecked |= doubt.unchecked,
        found => {
            let unchecked = doubt.unchecked || found.as_ref().is_some_and(|d| d.unchecked);
            *found = Some(Doubt { unchecked, ..doubt });
        }
    }
}

/// What @doubt of the logged operations is to a file: it cannot be verified, never more, as they are no
/// part of it. What was not read of them stays unchecked.
fn of_operations(doubt: Doubt) -> Doubt {
    Doubt {
        kind: doubt.kind.min(DoubtKind::Unverified),
        ..doubt
    }
}

/// Why a judgement ended early.
enum Stop {
    /// A node cannot be read: noted, and what is below it cannot be asked.
    Noted,
    /// There is no such inode. By its number alone that is no damage: a file deleted since.
    Missing(BchError),
    Engine(BchError),
}

impl From<BchError> for Stop {
    fn from(e: BchError) -> Stop {
        Stop::Engine(e)
    }
}

type Judged<T> = std::result::Result<T, Stop>;

/// What the extents of a file say of it.
#[derive(Default)]
struct Extents {
    /// The sectors allocated: what the inode counts in `bi_sectors`.
    sectors: u64,
    /// Where data ends that lies past the file's last block.
    past_end: Option<u64>,
    /// The engine replaced a key by one that says its data is lost.
    lost: bool,
    /// Space inside the file is reserved or not written yet: it counts in @sectors and reads as zeroes.
    unwritten: bool,
    /// The ranges of the reflink btree it points to.
    shared: Vec<Range<u64>>,
    /// The inode has one of a snapshot that there is not, whatever is said above.
    stray: bool,
}

impl Extents {
    /// @k counted, an extent of a file whose last block ends at sector @last. The sums and tests are the
    /// engine's (posix/check_extents.rs, `count_inode_sectors`, `check_extent`).
    fn count(&mut self, fs: &Fs, last: u64, k: BkeySC<'_>) {
        if k.is::<Allocation>() {
            self.sectors += u64::from(k.k.size);
        }
        let unwritten = k.extent_is_reservation(fs);
        self.unwritten |= unwritten && k.k.start_offset() < last;
        if k.k.p.offset > last && !unwritten {
            self.past_end = Some(k.k.p.offset);
        }
        self.lost |= k.is::<LostData>();
        if let Some(p) = k.arm::<ReflinkP>() {
            let from = p.v().idx();
            self.lost |= p.v().error();
            self.shared.push(from..from + u64::from(k.k.size));
        }
    }
}

/// Whether there is no snapshot @snapshot, so that no subvolume sees a key of it.
fn is_stray(fs: &Fs, snapshot: u32) -> bool {
    fs.snapshots.id_state(snapshot) == SnapshotIdState::SNAPSHOT_ID_empty
}

/// What size changes that the writer did not finish say of a file (posix/logged_ops.rs): the open
/// does not finish them (`norecovery`).
#[derive(Default)]
struct CutOff {
    /// A range was being inserted or collapsed: some extents are moved, others not.
    shifting: bool,
    /// The sizes it was being cut to. Set first: what lies past it is only not removed yet.
    truncated: Vec<u64>,
}

/// Whether an insert (@src before @dst, where the extents go) or a collapse at @state leaves the
/// file neither as it was nor as it was to be (data/io_misc.rs, `__resume_finsert`). A collapse
/// removes its range before the state changes; the size and the last state are set together.
fn half_shifted(state: LoggedOpFinsertState, src: u64, dst: u64) -> bool {
    match state {
        LoggedOpFinsertState::LOGGED_OP_FINSERT_start => dst < src,
        LoggedOpFinsertState::LOGGED_OP_FINSERT_finish => false,
        _ => true,
    }
}

/// What was @found of a file's snapshot, inode and extents, or else speaks against the @whole disk, if the
/// inode's sector sum does not tell that data is lost: it is not kept up, or a part of the file is reserved or
/// unwritten, which may hide data that was written there later and is lost with a node or a part of the journal.
/// Either reads as zeroes. No doubt comes of that alone.
fn without_sum(found: Option<Doubt>, whole: Option<&Doubt>) -> Option<Doubt> {
    let doubt = found.or_else(|| whole.cloned());
    doubt.map(|d| Doubt {
        unchecked: true,
        ..d
    })
}

/// The sectors that a file's inode has @counted (None: its sum is not kept up) more than @extents have; None if
/// that cannot be told. With a mark on the way to them (@marked) and space inside the file that is not written,
/// it cannot: data written there later may be lost, and the sums fit all the same.
fn not_there(counted: Option<u64>, extents: &Extents, marked: bool) -> Option<u64> {
    if marked && extents.unwritten {
        return None;
    }
    counted?.checked_sub(extents.sectors)
}

/// The inode @inum as its subvolume sees it, looked up in the btree and the journal's keys, without
/// the key cache: keep it so, the damage test (`Cut::Unplug`) checks it (docs/agents/choices.md,
/// 2026-12-23).
pub(crate) fn find_inode(
    fs: &Fs,
    inum: SubvolInum,
) -> std::result::Result<InodeUnpacked, BchError> {
    let trans = btree_trans!(fs);
    trans.lockrestart_do(|t| {
        let snapshot = subvolume::lookup(t, inum.subvol)?.snapshot();
        inode::find_by_inum_snapshot(t, inum.inum, snapshot, BtreeIterFlags::empty())
    })
}

/// What @of says of the entry at @at, a directory and an offset in it, as the subvolume @subvol sees it;
/// None if there is no entry.
fn entry_at<T>(
    fs: &Fs,
    subvol: u32,
    at: (u64, u64),
    of: impl Fn(Dirent<'_>) -> T,
) -> std::result::Result<Option<T>, BchError> {
    let trans = btree_trans!(fs);
    trans.lockrestart_do(|t| {
        let snapshot = subvolume::lookup(t, subvol)?.snapshot();
        let place = spos(at.0, at.1, snapshot);
        let mut iter = BtreeIter::new(t, Btree::dirents, place, BtreeIterFlags::empty());
        let entry = iter.peek_slot(t)?.and_then(Dirent::new);
        Ok(entry.map(&of))
    })
}

/// The directory and the name of the entry that the inode of the directory @dir remembers as its own. Not
/// checked: whether that entry leads to @dir.
pub(crate) fn remembered_entry(
    fs: &Fs,
    dir: SubvolInum,
) -> std::result::Result<(SubvolInum, OsString), BchError> {
    let bi = find_inode(fs, dir)?;
    if !bi.has_backpointer() {
        return Err(Errcode::ENOENT_inode_no_backpointer.into());
    }
    let parent = namei::parent_inum(dir, &bi);
    let at = (parent.inum, bi.bi_dir_offset);
    let name = entry_at(fs, parent.subvol, at, |d| d.name().to_os_string())?;
    let name = name.ok_or(Errcode::ENOENT_dirent_doesnt_match_inode)?;
    Ok((parent, name))
}

/// One question, on its way through the btrees.
struct Judge<'v> {
    vol: &'v Volume,
    fs: &'v Fs,
    found: Option<Doubt>,
    /// Damage was found that is not one of a file's data alone.
    of_index: bool,
}

/// @ranges sorted, those that touch or overlap as one.
fn joined(mut ranges: Vec<Range<u64>>) -> Vec<Range<u64>> {
    ranges.sort_by_key(|r| r.start);
    let mut out: Vec<Range<u64>> = Vec::new();
    for r in ranges {
        match out.last_mut() {
            Some(last) if r.start <= last.end => last.end = last.end.max(r.end),
            _ => out.push(r),
        }
    }
    out
}

/// The sector the last block of a file of @size bytes ends at, in blocks of @block bytes. Nothing
/// is past the end of a size that cannot be rounded up.
fn last_sector(size: u64, block: u64) -> u64 {
    size.checked_next_multiple_of(block).unwrap_or(u64::MAX) / SECTOR_BYTES
}

impl Judge<'_> {
    fn add(&mut self, kind: DoubtKind, why: impl Into<String>) {
        self.add_doubt(Doubt::new(kind, why));
    }

    fn add_doubt(&mut self, doubt: Doubt) {
        self.of_index |= doubt.kind == DoubtKind::Damaged;
        add_to(&mut self.found, doubt);
    }

    /// The file's data is damaged; the index says so, and is right.
    fn add_lost_data(&mut self, why: impl Into<String>) {
        add_to(&mut self.found, Doubt::new(DoubtKind::Damaged, why));
    }

    /// Whether a read of the volume failed, ever.
    fn read_failed(&self) -> bool {
        self.vol.watch.borrow().read_failed(self.fs)
    }

    /// @why is damage, or if a read failed perhaps only that.
    fn add_failure(&mut self, why: impl Into<String>) {
        let kind = if self.read_failed() {
            DoubtKind::Unread
        } else {
            DoubtKind::Damaged
        };
        self.add(kind, why);
    }

    /// The btree @btree has the root it had.
    fn root(&mut self, btree: Btree) -> Judged<()> {
        if self.vol.lost_root(btree) {
            self.add_failure(format!("btree {} lost its root", btree_name(btree.0)));
            return Err(Stop::Noted);
        }
        Ok(())
    }

    /// The nodes of @btree, from the root down to the leaves, that a walk over the keys @start to
    /// @end goes through. Each is read if it is not in memory, so the answer does not depend on
    /// what was read or evicted before.
    fn nodes(&mut self, btree: Btree, start: Bpos, end: Bpos) -> Judged<()> {
        self.root(btree)?;
        let trans = btree_trans!(self.fs);
        for level in (0..BTREE_MAX_DEPTH).rev() {
            let mut iter =
                BtreeNodeIter::new(&trans, btree, start, 0, level, BtreeIterFlags::READ_ERRORS);
            let mut unreadable = false;
            iter.for_each(&trans, |node| {
                let what = |says: &str| format!("a node of btree {} {says}", btree_name(btree.0));
                if node.flags.read_error(Relaxed) {
                    unreadable = true;
                    if self.vol.node_unread(node.key()).is_some() {
                        self.add(DoubtKind::Unread, what("could not be read"));
                    } else {
                        self.add(DoubtKind::Damaged, what("is not one"));
                    }
                } else if node.flags.need_rewrite_error(Relaxed) {
                    self.add(DoubtKind::Unverified, what("failed its checks"));
                }
                Ok(if node.key().k.p >= end {
                    ControlFlow::Break(())
                } else {
                    ControlFlow::Continue(())
                })
            })?;
            if unreadable {
                return Err(Stop::Noted);
            }
        }
        Ok(())
    }

    /// The snapshot the subvolume @subvol is read in. The whole btree of snapshots counts: it says
    /// which version of a key is seen.
    fn snapshot(&mut self, subvol: u32) -> Judged<u32> {
        let at = pos(0, subvol.into());
        self.nodes(Btree::subvolumes, at, at)?;
        self.nodes(Btree::snapshots, POS_MIN, SPOS_MAX)?;
        let trans = btree_trans!(self.fs);
        Ok(trans.lockrestart_do(|t| subvolume::lookup(t, subvol).map(|s| s.snapshot()))?)
    }

    /// The inode @inum.
    fn inode(&mut self, inum: SubvolInum) -> Judged<InodeUnpacked> {
        let at = |snapshot| spos(0, inum.inum, snapshot);
        self.nodes(Btree::inodes, at(0), at(u32::MAX))?;
        Ok(find_inode(self.fs, inum)?)
    }

    /// The nodes with every key of @inum in @btree, whose positions begin with the inode.
    fn all_of(&mut self, btree: Btree, inum: u64) -> Judged<()> {
        self.nodes(btree, spos(inum, 0, 0), spos(inum, u64::MAX, u32::MAX))
    }

    /// A key of it in @btree is a stray ([`is_stray`]): perhaps a newer one than what is seen, or one that only
    /// another subvolume saw.
    fn add_stray(&mut self, btree: Btree) {
        let btree = btree_name(btree.0);
        let why = format!("a key of it in btree {btree} is of a snapshot that there is not");
        self.add(DoubtKind::Unverified, why);
    }

    /// The data of @bi, the inode @inum, seen in @snapshot.
    fn data(&mut self, inum: SubvolInum, bi: &InodeUnpacked, snapshot: u32) -> Judged<()> {
        let cut_off = self.cut_off(inum)?;
        if cut_off.shifting {
            self.add(
                DoubtKind::Damaged,
                "its writer was stopped while it moved the file's data",
            );
        }
        self.all_of(Btree::extents, bi.bi_inum)?;
        let last = last_sector(bi.bi_size, self.fs.block_bytes());
        let extents = self.extents(bi.bi_inum, snapshot, last)?;
        if extents.stray {
            self.vol.watch.borrow_mut().stray();
            self.add_stray(Btree::extents);
        }
        if extents.lost {
            self.add_lost_data("its data is marked as lost");
        }
        let no_sum = bi.flag(InodeFlags::i_sectors_dirty);
        if no_sum || extents.unwritten {
            self.found = without_sum(self.found.take(), self.vol.whole.as_ref());
        }
        // An extent marked as lost still counts among the inode's sectors, but lost extents have a doubt of
        // their own already.
        if !no_sum && !extents.lost && extents.sectors != bi.bi_sectors {
            self.add(
                DoubtKind::Damaged,
                format!(
                    "{} sectors of data, its inode counts {}",
                    extents.sectors, bi.bi_sectors
                ),
            );
        }
        if let Some(end) = extents.past_end
            && !bi.flag(InodeFlags::i_size_dirty)
            && !cut_off.truncated.contains(&bi.bi_size)
        {
            self.add(
                DoubtKind::Damaged,
                format!("data up to sector {end}, the file ends at {last}"),
            );
        }
        for range in joined(extents.shared) {
            self.shared(range)?;
        }
        Ok(())
    }

    /// What the extents of @inum say, seen in @snapshot, its last block ending at sector @last. The keys of
    /// all snapshots are walked, for the strays. If they are of one alone and @snapshot sees that, they
    /// are what it sees, and are counted at once; or else those it sees are walked for themselves.
    fn extents(&self, inum: u64, snapshot: u32, last: u64) -> Judged<Extents> {
        let trans = btree_trans!(self.fs);
        let mut found = Extents::default();
        let (mut one, mut alone, mut stray) = (None, true, false);
        let start = spos(inum, 0, 0);
        let every = BtreeIterFlags::ALL_SNAPSHOTS;
        let mut iter = BtreeIter::new(&trans, Btree::extents, start, every);
        iter.for_each_max(&trans, spos(inum, u64::MAX, u32::MAX), |t, _, k| {
            let of = k.k.p.snapshot;
            if is_stray(self.fs, of) {
                stray = true;
                return Ok(ControlFlow::Break(()));
            }
            alone &= *one.get_or_insert(of) == of
                && is_ancestor(t, snapshot, of)
                && !k.k.key_type().is_extent_whiteout();
            if alone {
                found.count(self.fs, last, k);
            }
            Ok(ControlFlow::Continue(()))
        })?;
        if stray || !alone {
            found = Extents::default();
            let start = spos(inum, 0, snapshot);
            let mut iter = BtreeIter::new(&trans, Btree::extents, start, BtreeIterFlags::TRIM);
            iter.for_each_max(&trans, pos(inum, u64::MAX), |_, _, k| {
                found.count(self.fs, last, k);
                Ok(ControlFlow::<()>::Continue(()))
            })?;
        }
        found.stray = stray;
        Ok(found)
    }

    /// [`not_there`] of the inode @inum.
    fn missing(&mut self, inum: SubvolInum) -> Judged<Option<u64>> {
        let snapshot = self.snapshot(inum.subvol)?;
        let bi = self.inode(inum)?;
        self.all_of(Btree::extents, bi.bi_inum)?;
        let last = last_sector(bi.bi_size, self.fs.block_bytes());
        let extents = self.extents(bi.bi_inum, snapshot, last)?;
        let counted = (!bi.flag(InodeFlags::i_sectors_dirty)).then_some(bi.bi_sectors);
        let marked = self.found.is_some() || self.vol.whole.is_some();
        Ok(not_there(counted, &extents, marked))
    }

    /// What the logged operations say of @inum; a doubt of them is [`of_operations`].
    fn cut_off(&mut self, inum: SubvolInum) -> Judged<CutOff> {
        let ops = u64::from(LoggedOpsInum::LOGGED_OPS_INUM_logged_ops.0);
        let (start, end) = (pos(ops, 0), pos(ops, u64::MAX));
        let before = self.found.take();
        let asked = self.nodes(Btree::logged_ops, start, end);
        if let Some(doubt) = std::mem::replace(&mut self.found, before) {
            self.add_doubt(of_operations(doubt));
        }
        let mut found = CutOff::default();
        match asked {
            Err(Stop::Noted) => return Ok(found),
            asked => asked?,
        }
        let trans = btree_trans!(self.fs);
        let mut iter = BtreeIter::new(&trans, Btree::logged_ops, start, BtreeIterFlags::empty());
        iter.for_each_max(&trans, end, |_, _, k| {
            let is = |subvol: u32, of: u64| subvol == inum.subvol && of == inum.inum;
            if let Some(op) = k.arm::<LoggedOpTruncate>().map(|op| op.v())
                && is(op.subvol.get(), op.inum.get())
            {
                found.truncated.push(op.new_i_size.get());
            }
            if let Some(op) = k.arm::<LoggedOpFinsert>().map(|op| op.v())
                && is(op.subvol.get(), op.inum.get())
            {
                found.shifting |=
                    half_shifted(op.state.get(), op.src_offset.get(), op.dst_offset.get());
            }
            Ok(ControlFlow::<()>::Continue(()))
        })?;
        Ok(found)
    }

    /// The shared extents at @range of the reflink btree: all there.
    fn shared(&mut self, range: Range<u64>) -> Judged<()> {
        self.nodes(
            Btree::reflink,
            spos(0, range.start, 0),
            spos(0, range.end, u32::MAX),
        )?;
        let trans = btree_trans!(self.fs);
        let mut at = range.start;
        let mut iter = BtreeIter::new(
            &trans,
            Btree::reflink,
            pos(0, range.start),
            BtreeIterFlags::empty(),
        );
        iter.for_each_max(&trans, pos(0, u64::MAX), |_, _, k| {
            if k.k.start_offset() > at || !k.is::<Indirect>() {
                return Ok(ControlFlow::Break(()));
            }
            at = k.k.p.offset;
            Ok(if at >= range.end {
                ControlFlow::Break(())
            } else {
                ControlFlow::Continue(())
            })
        })?;
        if at < range.end {
            self.add(DoubtKind::Damaged, "shared data it points to is missing");
        }
        Ok(())
    }

    /// The inode @inum and what hangs on it.
    fn document(&mut self, inum: SubvolInum) -> Judged<()> {
        let found = self
            .snapshot(inum.subvol)
            .and_then(|snapshot| Ok((snapshot, self.inode(inum)?)));
        let (snapshot, bi) = found.map_err(|stop| match stop {
            Stop::Engine(e) if e.matches(Errno::ENOENT) => Stop::Missing(e),
            stop => stop,
        })?;
        let at = |snapshot| spos(0, inum.inum, snapshot);
        if self.vol.has_stray(Btree::inodes, at(0), at(u32::MAX))? {
            self.add_stray(Btree::inodes);
        }
        if bi.bi_mode.is_dir() {
            self.all_of(Btree::dirents, inum.inum)
        } else if bi.bi_mode.is_reg() || bi.bi_mode.is_lnk() {
            self.data(inum, &bi, snapshot)
        } else {
            Ok(())
        }
    }

    /// The entry @name of the directory @dir.
    fn entry(&mut self, dir: SubvolInum, name: &OsStr) -> Judged<()> {
        self.snapshot(dir.subvol)?;
        let bi = self.inode(dir)?;
        self.root(Btree::dirents)?;
        let hash = bcachefs_kernel::posix::str_hash::hash_info_init(self.fs, &bi)?;
        let trans = btree_trans!(self.fs);
        let (offset, target) = trans.lockrestart_do(|t| {
            let mut iter = BtreeIter::uninit(t.trans());
            let none = BtreeIterFlags::empty();
            let k = dirent::lookup_key(t, &mut iter, dir, &hash, name, none)?;
            let target = match Dirent::from(k).target() {
                DirentTarget::Inode { inum, .. } => Some(inum),
                DirentTarget::Subvol { .. } => None,
            };
            Ok((k.k.p.offset, target))
        })?;
        drop(trans);
        self.nodes(
            Btree::dirents,
            spos(dir.inum, offset, 0),
            spos(dir.inum, offset, u32::MAX),
        )?;
        match target {
            Some(inum) => self.names_back(SubvolInum { inum, ..dir }, (dir.inum, offset)),
            None => Ok(()),
        }
    }

    /// The inode @inum, which the entry @at names, a directory and an offset in it, remembers an entry
    /// that names it: @at, or if it has several names one of the others. As the engine's own lookup
    /// checks it on Linux (posix/namei.rs, `check_dirent_inode_dirent`), so that an entry that
    /// leads to another file is noticed. One that remembers none is as it may be. A subvolume's
    /// root is left out: its entry names the subvolume.
    fn names_back(&mut self, inum: SubvolInum, at: (u64, u64)) -> Judged<()> {
        let bi = find_inode(self.fs, inum)?;
        let back = (bi.bi_dir, bi.bi_dir_offset);
        if bi.bi_subvol != 0 || !bi.has_backpointer() || back == at {
            return Ok(());
        }
        if bi.bi_mode.is_dir() || bi.bi_nlink == 0 {
            self.add(
                DoubtKind::Damaged,
                "the entry leads to what has one name, another",
            );
            return Ok(());
        }
        let place = |snapshot| spos(back.0, back.1, snapshot);
        self.nodes(Btree::dirents, place(0), place(u32::MAX))?;
        let names = entry_at(
            self.fs,
            inum.subvol,
            back,
            |d| matches!(d.target(), DirentTarget::Inode { inum: named, .. } if named == inum.inum),
        )?;
        if names != Some(true) {
            self.add(
                DoubtKind::Damaged,
                "the entry leads to what remembers another name, which is not there",
            );
        }
        Ok(())
    }
}

impl Volume {
    /// What speaks against the inode @inum and what hangs on it: a file's or symlink's data, a
    /// directory's names. None: it can be trusted, except that the data itself is not read; a wrong
    /// checksum there fails the read. Not judged: by which names it was found
    /// ([`Volume::doubt_of_entry`]). An inode that is not there is an error, also if a node on the way
    /// failed its checksum: whether there was one is for the caller to know, by what refers to it
    /// ([`Volume::doubt_of_failure`]). Once a read of the volume failed it is a doubt.
    pub fn doubt(&self, inum: SubvolInum) -> Result<Option<Doubt>> {
        let failed = |e| Error::engine(format!("judging {}:{}", inum.subvol, inum.inum), e);
        self.judge(failed, |judge| judge.document(inum))
    }

    /// What speaks against the entry @name of the directory @dir leading where it does: the
    /// directory's own inode, and the entry. Not judged: the directory's other names, nor the way
    /// to it.
    pub fn doubt_of_entry(&self, dir: SubvolInum, name: &OsStr) -> Result<Option<Doubt>> {
        let failed = |e| Error::entry("judging", name, dir, e);
        self.judge(failed, |judge| judge.entry(dir, name))
    }

    /// What the failure @why of a call says of what it asked for: that it is damaged, or once a read
    /// of the volume failed perhaps only that.
    pub fn doubt_of_failure(&self, why: impl Into<String>) -> Doubt {
        let mut judge = self.judge_of();
        judge.add_failure(why);
        self.told(judge.found, judge.of_index)
            .expect("the failure just added")
    }

    /// Whether there is no subvolume @subvol, asked without the engine counting that as damage, as it does
    /// when it looks one up. False also if that cannot be told.
    pub fn lacks_subvolume(&self, subvol: u32) -> bool {
        if self.lost_root(Btree::subvolumes) {
            return false;
        }
        let trans = btree_trans!(self.engine());
        let at = pos(0, subvol.into());
        let there = trans.lockrestart_do(|t| {
            let mut iter = BtreeIter::new(t, Btree::subvolumes, at, BtreeIterFlags::empty());
            let there = iter.peek_slot(t)?.is_some_and(|k| k.is::<Subvolume>());
            Ok(there)
        });
        matches!(there, Ok(false))
    }

    /// Whether a key of @btree from @start to @end is a stray ([`is_stray`]); known as damage from then on. Not
    /// looked for where the journal could not be read whole: the snapshot may be a newer one. Nor behind a node
    /// that cannot be read: it is no answer about these keys, may have none of them, and is damage by itself.
    pub(crate) fn has_stray(
        &self,
        btree: Btree,
        start: Bpos,
        end: Bpos,
    ) -> std::result::Result<bool, BchError> {
        let older = |doubt: &Doubt| doubt.kind == DoubtKind::Unread;
        if self.whole.as_ref().is_some_and(older) {
            return Ok(false);
        }
        let fs = self.engine();
        let trans = btree_trans!(fs);
        let mut iter = BtreeIter::new(&trans, btree, start, BtreeIterFlags::ALL_SNAPSHOTS);
        let walked = iter.for_each_max(&trans, end, |_, _, k| {
            Ok(if is_stray(fs, k.k.p.snapshot) {
                ControlFlow::Break(true)
            } else if k.k.p >= end {
                // The walk would look for the next key first, in the next node if this one has no more.
                ControlFlow::Break(false)
            } else {
                ControlFlow::Continue(())
            })
        });
        let stray = match walked {
            Err(e) if says_node_unreadable(e) => false,
            walked => walked?,
        };
        if stray {
            self.watch.borrow_mut().stray();
        }
        Ok(stray)
    }

    /// The place of the first entry from @from on that the directory @dir lists, whatever is wrong with it.
    pub(crate) fn next_entry(
        &self,
        dir: SubvolInum,
        from: u64,
    ) -> std::result::Result<Option<u64>, BchError> {
        let trans = btree_trans!(self.engine());
        let snapshot =
            trans.lockrestart_do(|t| subvolume::lookup(t, dir.subvol).map(|s| s.snapshot()))?;
        let mut next = None;
        let start = spos(dir.inum, from, snapshot);
        let mut iter = BtreeIter::new(&trans, Btree::dirents, start, BtreeIterFlags::empty());
        iter.for_each_max(&trans, pos(dir.inum, u64::MAX), |_, _, k| {
            // A subvolume's entry is listed in one subvolume only.
            let elsewhere = |d: Dirent<'_>| {
                matches!(d.target(), DirentTarget::Subvol { parent, .. } if parent != dir.subvol)
            };
            if Dirent::new(k).is_none_or(elsewhere) {
                return Ok(ControlFlow::Continue(()));
            }
            next = Some(k.k.p.offset);
            Ok(ControlFlow::Break(()))
        })?;
        Ok(next)
    }

    /// Whether the btree @btree is without the root it had.
    pub(crate) fn lost_root(&self, btree: Btree) -> bool {
        let error = self.engine().btree.cache.roots.error(btree.0).is_some();
        error || self.watch.borrow().rootless().contains(&btree)
    }

    /// Why reads failed at the places @key, a node's, says it is; None if none did.
    pub(crate) fn node_unread(&self, key: &BkeyI) -> Option<Cause> {
        let fs = self.engine();
        let watch = self.watch.borrow();
        let Some(failed) = watch.failed() else {
            return watch.why_reads_failed(fs);
        };
        let bytes = u64::from(fs.btree_sectors()) * SECTOR_BYTES;
        let key = BkeySC::from(key)
            .arm::<BtreePtrs>()
            .expect("a btree node's key, its pointer");
        let causes = key.ptrs(fs).flat_map(|ptr| {
            let at = ptr.offset() * SECTOR_BYTES;
            let members = self.members.iter().enumerate();
            members
                .filter(|(_, member)| member.number == ptr.dev())
                .filter_map(|(source, _)| failed.cause_over(source, &(at..at + bytes)))
                .collect::<Vec<_>>()
        });
        causes.reduce(worse)
    }

    /// The bytes of the regular file @inum that its inode counts and no extent has: data that is gone,
    /// or space set aside for some. They are not in the [`Gaps`] of a rescue, as they read as
    /// zeroes like a hole and nothing says where they are. None if it cannot be told: a node on the
    /// way cannot be read, the two numbers do not fit together or the inode's is not kept up, or something on
    /// the way failed its checks and a part of the file is reserved or not written yet, as data written there
    /// later may then be lost with no difference. Such space past the file's end does not matter.
    ///
    /// [`Gaps`]: crate::Gaps
    pub fn missing(&self, inum: SubvolInum) -> Result<Option<u64>> {
        let begin = self.begin();
        let found = match self.judge_of().missing(inum) {
            Ok(sectors) => Ok(sectors.and_then(|n| n.checked_mul(SECTOR_BYTES))),
            Err(Stop::Noted) => Ok(None),
            Err(Stop::Missing(e) | Stop::Engine(e)) => Err(Error::engine(
                format!("the sums of {}:{}", inum.subvol, inum.inum),
                e,
            )),
        };
        self.noted(begin, found)
    }

    /// @doubt, about to be told. Damage is known of the whole volume from then on, @of_index or of a file's
    /// data.
    fn told(&self, doubt: Option<Doubt>, of_index: bool) -> Option<Doubt> {
        if doubt.as_ref().is_some_and(|d| d.kind == DoubtKind::Damaged) {
            let mut watch = self.watch.borrow_mut();
            if of_index {
                watch.refused();
            } else {
                watch.data_wrong();
            }
        }
        doubt
    }

    fn judge_of(&self) -> Judge<'_> {
        Judge {
            vol: self,
            fs: self.engine(),
            found: None,
            of_index: false,
        }
    }

    fn judge(
        &self,
        failed: impl Fn(BchError) -> Error,
        ask: impl FnOnce(&mut Judge) -> Judged<()>,
    ) -> Result<Option<Doubt>> {
        // An older state is read: a wrong node may be a sound one, used again since.
        if self
            .whole
            .as_ref()
            .is_some_and(|d| d.kind == DoubtKind::Unread)
        {
            return Ok(self.whole.clone());
        }
        let begin = self.begin();
        let mut judge = self.judge_of();
        match ask(&mut judge) {
            Ok(()) | Err(Stop::Noted) => {}
            Err(Stop::Engine(e)) if e.matches(Errno::ENOMEM) => {
                return self.noted(begin, Err(failed(e)));
            }
            Err(Stop::Missing(e)) if !judge.read_failed() => {
                return self.noted(begin, Err(failed(e)));
            }
            Err(Stop::Missing(e) | Stop::Engine(e)) => judge.add_failure(e.to_string()),
        }
        let found = Doubt::worst(judge.found, self.whole.clone());
        let found = self.told(found, judge.of_index);
        self.noted(begin, Ok(found))
    }

    /// Whether a read of the journal failed: the state read may then be an older one.
    fn journal_unread(&self) -> bool {
        let watch = self.watch.borrow();
        match watch.failed() {
            Some(failed) => self
                .members
                .iter()
                .enumerate()
                .any(|(source, member)| member.journal.iter().any(|r| failed.over(source, r))),
            None => {
                let fs = self.engine();
                !fs.flags.get(FsFlag::clean_recovery) && watch.read_failed(fs)
            }
        }
    }

    /// What the open met that no single file explains: a journal whose newest changes were not all
    /// read, or not verified. Damage that the disk only recorded earlier is not one.
    pub(crate) fn doubt_of_the_open(&self) -> Option<Doubt> {
        let watch = self.watch.borrow();
        let journal = |origin| {
            let mut signs = watch.damage().signs(origin);
            signs.any(|s| matches!(s, Sign::Error(name) if is_journal_error(name)))
        };
        if self.journal_unread() || journal(Origin::Unread) {
            let why = "the journal could not be read whole";
            return Some(Doubt::new(DoubtKind::Unread, why));
        }
        let unverified = self.engine().journal_keys_get().is_some_and(|journal| {
            let mut replays = journal.value().replays();
            replays.any(|(replay, _)| !replay.csum_good)
        });
        (unverified || journal(Origin::Found)).then(|| {
            let why = "a part of the journal failed its checks";
            Doubt::new(DoubtKind::Unverified, why)
        })
    }
}

/// Whether the engine's error @name is one of the journal's own.
fn is_journal_error(name: &str) -> bool {
    name.starts_with("jset_") || name.starts_with("journal_entr")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn damaged_wins_over_unverified_and_that_over_unread() {
        use DoubtKind as K;
        let cases: [(&[K], Option<K>, bool); 8] = [
            (&[], None, false),
            (&[K::Unread], Some(K::Unread), true),
            (&[K::Unverified], Some(K::Unverified), false),
            (&[K::Damaged], Some(K::Damaged), false),
            (&[K::Unverified, K::Damaged], Some(K::Damaged), false),
            (&[K::Unread, K::Unverified], Some(K::Unverified), true),
            (&[K::Unread, K::Damaged], Some(K::Damaged), true),
            (
                &[K::Unread, K::Unverified, K::Damaged],
                Some(K::Damaged),
                true,
            ),
        ];
        for (kinds, worst, unchecked) in cases {
            let one = |kind: &K| Some(Doubt::new(*kind, "z"));
            let said =
                |d: Option<Doubt>| (d.as_ref().map(|d| d.kind), d.is_some_and(|d| d.unchecked));
            let up = kinds.iter().map(one).fold(None, Doubt::worst);
            assert_eq!(said(up), (worst, unchecked), "{kinds:?}");
            let down = kinds.iter().rev().map(one).fold(None, Doubt::worst);
            assert_eq!(said(down), (worst, unchecked), "{kinds:?}, the worst first");
        }
        let [a, b] = ["a", "b"].map(|why| Some(Doubt::new(K::Unverified, why)));
        assert_eq!(Doubt::worst(a.clone(), b.clone()), b);
        assert_eq!(Doubt::worst(b.clone(), a), b);
    }

    #[test]
    fn what_is_unchecked_stays_so_whatever_is_found_before_or_after() {
        use DoubtKind as K;
        let doubt = |kind, unchecked| Doubt {
            unchecked,
            ..Doubt::new(kind, "z")
        };
        for (first, then, is) in [
            (
                (K::Unread, true),
                (K::Unverified, false),
                (K::Unverified, true),
            ),
            (
                (K::Unverified, false),
                (K::Unread, true),
                (K::Unverified, true),
            ),
            (
                (K::Unverified, true),
                (K::Unverified, false),
                (K::Unverified, true),
            ),
            (
                (K::Unverified, false),
                (K::Unverified, false),
                (K::Unverified, false),
            ),
            (
                (K::Unverified, false),
                (K::Damaged, false),
                (K::Damaged, false),
            ),
        ] {
            let mut found = None;
            for (kind, unchecked) in [first, then] {
                add_to(&mut found, doubt(kind, unchecked));
            }
            assert_eq!(found, Some(doubt(is.0, is.1)), "{first:?}, then {then:?}");
        }
        for (kind, is) in [
            (K::Damaged, K::Unverified),
            (K::Unverified, K::Unverified),
            (K::Unread, K::Unread),
        ] {
            for unchecked in [false, true] {
                let of = of_operations(doubt(kind, unchecked));
                assert_eq!(of, doubt(is, unchecked), "{kind:?}");
            }
        }
    }

    #[test]
    fn without_its_sum_a_file_with_a_doubt_is_unchecked() {
        let [found, whole] = ["found", "whole"].map(|why| Doubt::new(DoubtKind::Unverified, why));
        let unchecked = |d: &Doubt| {
            Some(Doubt {
                unchecked: true,
                ..d.clone()
            })
        };
        assert_eq!(without_sum(None, None), None, "the sum alone is no doubt");
        assert_eq!(without_sum(None, Some(&whole)), unchecked(&whole));
        for whole in [None, Some(&whole)] {
            let is = without_sum(Some(found.clone()), whole);
            assert_eq!(is, unchecked(&found));
        }
    }

    #[test]
    fn what_is_not_there_cannot_be_told_with_a_mark_and_unwritten_space() {
        let extents = |unwritten| Extents {
            sectors: 8,
            unwritten,
            ..Extents::default()
        };
        for (counted, missing) in [
            (Some(8), Some(0)),
            (Some(24), Some(16)),
            (Some(0), None),
            (None, None),
        ] {
            for (unwritten, marked) in [(false, false), (false, true), (true, false)] {
                let is = not_there(counted, &extents(unwritten), marked);
                assert_eq!(is, missing, "{counted:?}, {unwritten}, {marked}");
            }
            assert_eq!(
                not_there(counted, &extents(true), true),
                None,
                "{counted:?}"
            );
        }
    }

    #[test]
    fn a_shift_is_whole_only_before_it_begins_and_after_its_end() {
        use LoggedOpFinsertState as S;
        let (insert, collapse) = ((8, 16), (16, 8));
        for (state, (src, dst), half) in [
            (S::LOGGED_OP_FINSERT_start, insert, false),
            (S::LOGGED_OP_FINSERT_start, collapse, true),
            (S::LOGGED_OP_FINSERT_shift_extents, insert, true),
            (S::LOGGED_OP_FINSERT_shift_extents, collapse, true),
            (S::LOGGED_OP_FINSERT_finish, insert, false),
            (S::LOGGED_OP_FINSERT_finish, collapse, false),
            // One this engine does not know.
            (LoggedOpFinsertState(9), insert, true),
        ] {
            assert_eq!(
                half_shifted(state, src, dst),
                half,
                "{} {src} {dst}",
                state.0
            );
        }
    }

    #[test]
    fn a_file_ends_with_its_last_block() {
        for (size, end) in [(0, 0), (1, 8), (4096, 8), (4097, 16)] {
            assert_eq!(last_sector(size, 4096), end, "{size}");
        }
        assert_eq!(last_sector(u64::MAX, 4096), u64::MAX / SECTOR_BYTES);
    }

    #[test]
    fn ranges_that_touch_are_one() {
        assert_eq!(joined(vec![8..16, 0..8, 32..40, 33..35]), [0..16, 32..40]);
        assert!(joined(Vec::new()).is_empty());
    }

    #[test]
    fn the_journals_errors_are_known_by_name() {
        assert!(is_journal_error("journal_entries_missing"));
        assert!(is_journal_error("jset_unknown_csum"));
        assert!(!is_journal_error("bset_bad_csum"));
    }
}
