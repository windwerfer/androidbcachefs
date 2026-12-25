// SPDX-License-Identifier: GPL-2.0-only
//! What can still be read of a damaged file (docs/agents/plan-damage.md, D6), rule R4: zeroes at
//! their place for what is known to be lost, and which bytes those are. Only
//! [`Volume::rescue_at`] does this; no other read gives zeroes for what failed. The btrees are asked
//! first where the file's data is, so that the engine is never asked for what they do not have; then
//! what fails is read again in the smallest units that can fail alone. What those are, and what
//! stays an error: docs/agents/choices.md, 2026-12-24.

use std::ops::{ControlFlow, Range};
use std::sync::atomic::Ordering::Relaxed;

use bcachefs_kernel::btree::bkey::prelude::*;
use bcachefs_kernel::btree::bkey::{BkeySC, pos, spos};
use bcachefs_kernel::btree::iter::{BtreeIter, BtreeIterFlags, BtreeNodeIter};
use bcachefs_kernel::btree_trans;
use bcachefs_kernel::data::ptrs::{BkeyVPtrs, Ptrs};
use bcachefs_kernel::data::reflink::Indirect;
use bcachefs_kernel::data::reflink_format::ReflinkP;
use bcachefs_kernel::errcode::{BchError, Errcode};
use bcachefs_kernel::format::{BTREE_MAX_DEPTH, Bpos, Btree};
use bcachefs_kernel::fs::Fs;
use bcachefs_kernel::posix::inode::InodeUnpacked;
use bcachefs_kernel::snapshots::subvolume;

use crate::damage::says_node_unreadable;
use crate::{
    Cause, Error, Kind, Piece, Result, SECTOR_BYTES, SubvolInum, Volume, pieces, says_damaged,
    twice,
};

/// The most ranges [`Ranges`] keeps, so that a disk cannot make it grow without an end.
const RANGES_MAX: usize = 16 << 10;

/// Ranges of a file's bytes, sorted, none touching another; a byte added twice is in it once.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Ranges {
    kept: Vec<Range<u64>>,
    more: bool,
}

impl Ranges {
    pub fn add(&mut self, range: Range<u64>) {
        if range.is_empty() {
            return;
        }
        let from = self.kept.partition_point(|k| k.end < range.start);
        let to = self.kept.partition_point(|k| k.start <= range.end);
        if from < to {
            let start = self.kept[from].start.min(range.start);
            self.kept[from] = start..self.kept[to - 1].end.max(range.end);
            self.kept.drain(from + 1..to);
        } else if self.kept.len() < RANGES_MAX {
            self.kept.insert(from, range);
        } else {
            self.more = true;
        }
    }

    fn extend(&mut self, other: Ranges) {
        other.kept.into_iter().for_each(|r| self.add(r));
        self.more |= other.more;
    }

    pub fn as_slice(&self) -> &[Range<u64>] {
        &self.kept
    }

    /// How many bytes they have; with [`Self::more`] at least so many.
    pub fn bytes(&self) -> u64 {
        self.kept.iter().map(|r| r.end - r.start).sum()
    }

    /// Whether there were more ranges than are kept.
    pub fn more(&self) -> bool {
        self.more
    }
}

/// The bytes that rescue reads of one file gave as zeroes because they could not be had. A hole of a
/// sparse file is not among them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Gaps {
    /// The file has data there, and it is lost.
    pub lost: Ranges,
    /// Nobody can tell: the part of the btree that says what is there cannot be read, so there may be data
    /// or a hole; or a writer has marked it as shared data that it did not find.
    pub unknown: Ranges,
}

impl Gaps {
    pub fn is_empty(&self) -> bool {
        self.lost.kept.is_empty() && self.unknown.kept.is_empty()
    }

    fn extend(&mut self, other: Gaps) {
        self.lost.extend(other.lost);
        self.unknown.extend(other.unknown);
    }
}

/// How a part of a file can be had.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum How {
    /// All of it or nothing: a checksum or a compression over the whole; a hole.
    Whole,
    /// Each block by itself: nothing covers more.
    Blocks,
    /// Not at all: the index says that there is data, and that it is lost.
    Lost,
    /// Not at all: the index cannot be read there, or is itself in doubt.
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Part {
    at: Range<u64>,
    how: How,
}

/// @found, sorted by where they end, as parts that cover @range once: of two that overlap the first
/// counts, and where there is none it is @rest.
fn cover(range: Range<u64>, found: impl IntoIterator<Item = Part>, rest: How) -> Vec<Part> {
    let mut parts = Vec::new();
    let mut at = range.start;
    for Part { at: found, how } in found {
        let (start, end) = (found.start.max(at), found.end.min(range.end));
        if start >= end {
            continue;
        }
        if at < start {
            parts.push(Part {
                at: at..start,
                how: rest,
            });
        }
        parts.push(Part {
            at: start..end,
            how,
        });
        at = end;
    }
    if at < range.end {
        parts.push(Part {
            at: at..range.end,
            how: rest,
        });
    }
    parts
}

/// What is lost of what a read asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Lost {
    Nothing,
    /// Something: what arrived is wrong, also when read again, or is marked as lost.
    Damaged,
    /// Something, and the device said that it cannot read its medium there.
    Medium,
}

/// What @read says is lost. A failure that has another reason is an error of the rescue too: also if
/// wrong data was seen before the device was gone or did not answer, as another copy may be right.
fn lost(read: Result<()>) -> Result<Lost> {
    let Err(e) = read else {
        return Ok(Lost::Nothing);
    };
    let of_data = |e: BchError| e.matches(Errcode::data_read) || says_damaged(e);
    let known = e.engine_error().is_some_and(of_data);
    match (e.cause(), e.device.as_ref().map(|(cause, _)| *cause)) {
        (Cause::Damaged, None | Some(Cause::Medium)) if known => Ok(Lost::Damaged),
        (Cause::Medium, _) if known => Ok(Lost::Medium),
        _ => Err(e),
    }
}

/// The smallest units of @want, a range in a part that can be had as @how says, that can be lost alone.
fn units(want: &Range<u64>, how: How, block: u64) -> impl Iterator<Item = Range<u64>> {
    let mut at = want.start;
    let last = want.end;
    std::iter::from_fn(move || {
        let end = match how {
            How::Blocks => (at - at % block).saturating_add(block).min(last),
            _ => last,
        };
        let unit = at..end;
        at = end;
        (!unit.is_empty()).then_some(unit)
    })
}

/// @out filled with the bytes @wanted of a file, of which @parts say how they can be had, in blocks of
/// @block bytes. @read gives a range, or fails and leaves what it was to fill as it was. What is lost is
/// zeroes and in @gaps. Each part is read by itself, and if that fails each unit of it: what lies on a
/// bad sector is so read twice, however long the call is. A unit is lost only if a read of a part of it
/// fails, so the answer does not depend on how the caller cuts a file into reads.
fn fill(
    parts: &[Part],
    wanted: Range<u64>,
    block: u64,
    out: &mut [u8],
    gaps: &mut Gaps,
    mut read: impl FnMut(Range<u64>, &mut [u8]) -> Result<()>,
) -> Result<()> {
    out.fill(0);
    let place = |r: &Range<u64>| (r.start - wanted.start) as usize..(r.end - wanted.start) as usize;
    for part in parts {
        let want = part.at.start.max(wanted.start)..part.at.end.min(wanted.end);
        if want.is_empty() {
            continue;
        }
        match part.how {
            How::Lost => gaps.lost.add(want),
            How::Unknown => gaps.unknown.add(want),
            How::Whole | How::Blocks => {
                let first = lost(read(want.clone(), &mut out[place(&want)]))?;
                if first == Lost::Nothing {
                    continue;
                }
                for unit in units(&want, part.how, block) {
                    // Wrong data was read twice already.
                    let again = first == Lost::Medium || unit != want;
                    let into = &mut out[place(&unit)];
                    if !again || lost(read(unit.clone(), into))? != Lost::Nothing {
                        gaps.lost.add(unit);
                    }
                }
            }
        }
    }
    Ok(())
}

/// What a key says of the sectors it covers.
enum Says {
    Is(How),
    /// They are in the reflink btree, the first one here.
    Shared(u64),
    /// The same, with a writer's mark that they were not there.
    Doubted,
}

/// What the key @k of @btree says. A pointer without checksum and compression can be read by blocks,
/// whatever the others are. A key that marks its data as lost is had whole: its read says so.
fn says(fs: &Fs, btree: Btree, k: BkeySC<'_>) -> Says {
    if btree == Btree::reflink && !k.is::<Indirect>() {
        return Says::Is(How::Lost);
    }
    if let Some(p) = k.arm::<ReflinkP>() {
        return if p.v().error() {
            Says::Doubted
        } else {
            Says::Shared(p.v().idx())
        };
    }
    let blocks = k
        .arm::<Ptrs>()
        .is_some_and(|k| k.ptrs_decoded(fs).any(|d| !d.p.crc.is_encoded()));
    Says::Is(if blocks { How::Blocks } else { How::Whole })
}

/// Whether what reads that failed for @cause did not give is lost: they failed on a bad medium only, or
/// none failed and what arrived is wrong.
fn is_lost_for(cause: Option<Cause>) -> bool {
    matches!(cause, None | Some(Cause::Medium))
}

/// Up to where the offsets of @inode cannot be looked up in @snapshot, or @last, for a node that ends at
/// @end and cannot be read: a key is looked up by the first position after its offset.
fn unknown_to(end: Bpos, inode: u64, snapshot: u32, last: u64) -> u64 {
    if end.inode != inode {
        last
    } else if snapshot > end.snapshot {
        end.offset - 1
    } else {
        end.offset
    }
}

impl Volume {
    /// The regular file @inum's bytes from @offset into @buf, as [`Volume::read_at`] counts them, but
    /// zeroes for those that are lost, which are added to @gaps: data that is wrong each time it is
    /// read or lies on a bad sector, and data that the btrees say is lost. Any other failure is an error
    /// and changes nothing in @gaps: a device that is gone or does not answer, or an error this code does
    /// not know. The same range gives the same bytes, however the reads are cut.
    ///
    /// @gaps only grows: what a later read of the same bytes gave whole stays in it. A caller that wants
    /// the gaps of one pass begins with an empty one.
    ///
    /// Not told: extents that are gone without a trace read as zeroes like a hole
    /// ([`Volume::missing`]), and wrong data stored without a checksum looks right. A file that only
    /// cannot be verified ([`Volume::doubt`] says so) is read as it is. An inode that cannot be read
    /// is an error.
    pub fn rescue_at(
        &mut self,
        inum: SubvolInum,
        offset: u64,
        buf: &mut [u8],
        gaps: &mut Gaps,
    ) -> Result<usize> {
        let begin = self.begin();
        let bi = self.noted(begin, self.inode_of(inum, Kind::File))?;
        let end = bi.bi_size.min(offset.saturating_add(buf.len() as u64));
        let block = self.fs.block_bytes();
        let mut found = Gaps::default();
        let mut done = 0;
        for p in pieces(offset, end, block) {
            let begin = self.begin();
            let parts = self.noted(begin, self.parts(inum, p))?;
            let from = p.start + p.skip as u64;
            fill(
                &parts,
                from..from + p.take as u64,
                block,
                &mut buf[done..done + p.take],
                &mut found,
                |want, into| self.read_or_nothing(inum, &bi, want, into),
            )?;
            done += p.take;
        }
        gaps.extend(found);
        Ok(done)
    }

    /// @into filled with the bytes @want of @inum, whose inode is @bi and which are part of one
    /// [`Piece`], or left as it is. The volume's buffer is emptied before each read: a read that
    /// failed leaves wrong bytes in it, and another file's may be there.
    fn read_or_nothing(
        &mut self,
        inum: SubvolInum,
        bi: &InodeUnpacked,
        want: Range<u64>,
        into: &mut [u8],
    ) -> Result<()> {
        let mut one = pieces(want.start, want.end, self.fs.block_bytes());
        let p = one.next().expect("a range that is not empty");
        let read = twice(|| {
            self.buf[..p.len].fill(0);
            self.read_once(inum, bi, p)
        });
        if let Err(e) = read {
            self.watch.borrow_mut().call_failed(&e, false);
            return Err(e);
        }
        into.copy_from_slice(&self.buf[p.skip..p.skip + p.take]);
        Ok(())
    }

    /// How the bytes of the piece @p of @inum can be had.
    fn parts(&self, inum: SubvolInum, p: Piece) -> Result<Vec<Part>> {
        let start = p.start / SECTOR_BYTES;
        let sectors = start..start + p.len as u64 / SECTOR_BYTES;
        let snapshot = {
            let trans = btree_trans!(self.engine());
            trans.lockrestart_do(|t| subvolume::lookup(t, inum.subvol).map(|s| s.snapshot()))
        }
        .map_err(|e| Error::engine(format!("the snapshot of subvolume {}", inum.subvol), e))?;
        let mut parts = Vec::new();
        let mut damaged = false;
        for (at, says) in self.keys(Btree::extents, inum.inum, snapshot, sectors.clone())? {
            match says {
                Says::Is(how) => parts.push(Part { at, how }),
                // Not looked for: asked for data that is there again, the engine would take the
                // mark away, which is a write.
                Says::Doubted => {
                    damaged = true;
                    parts.push(Part {
                        at,
                        how: How::Unknown,
                    });
                }
                Says::Shared(idx) => {
                    let from = at.start.max(sectors.start);
                    let to = at.end.min(sectors.end).max(from);
                    let idx = idx.saturating_add(from - at.start);
                    let shared = self.shared_parts(idx..idx.saturating_add(to - from))?;
                    damaged |= shared.iter().any(|p| p.how == How::Lost);
                    parts.extend(shared.into_iter().map(|p| Part {
                        at: from + (p.at.start - idx)..from + (p.at.end - idx),
                        // That there is data the file's own key says.
                        how: match p.how {
                            How::Unknown => How::Lost,
                            how => how,
                        },
                    }));
                }
            }
        }
        if damaged {
            self.watch.borrow_mut().data_wrong();
        }
        let mut parts = cover(sectors, parts, How::Whole);
        for part in &mut parts {
            part.at = part.at.start.saturating_mul(SECTOR_BYTES)
                ..part.at.end.saturating_mul(SECTOR_BYTES);
        }
        Ok(parts)
    }

    /// How the sectors @range of the reflink btree can be had. The engine is not to be asked for those it
    /// does not have: a missing one is a reason for it to repair the disk.
    fn shared_parts(&self, range: Range<u64>) -> Result<Vec<Part>> {
        let keys = self.keys(Btree::reflink, 0, 0, range.clone())?;
        let found = keys.into_iter().map(|(at, says)| Part {
            at,
            how: match says {
                Says::Is(how) => how,
                Says::Shared(_) | Says::Doubted => How::Lost,
            },
        });
        Ok(cover(range, found, How::Lost))
    }

    /// What the keys of @btree over the offsets @range of @inode say, seen in @snapshot, sorted by where
    /// they end; the first and the last may reach out of @range. Where a node cannot be read, up to its
    /// end, they are unknown, if it is lost; else that is the error. A key of the next node that begins
    /// there is unknown there too: the engine finds data by the node its place belongs to.
    fn keys(
        &self,
        btree: Btree,
        inode: u64,
        snapshot: u32,
        range: Range<u64>,
    ) -> Result<Vec<(Range<u64>, Says)>> {
        let fs = self.engine();
        let failed = |e| {
            let sectors = format!("{}..{}", range.start, range.end);
            Error::engine(
                format!("looking up the sectors {sectors} of inode {inode}"),
                e,
            )
        };
        if self.lost_root(btree) {
            if !is_lost_for(self.watch.borrow().why_reads_failed(fs)) {
                return Err(failed(Errcode::btree_node_read_error.into()));
            }
            return Ok(vec![(range, Says::Is(How::Unknown))]);
        }
        let mut found = Vec::new();
        let mut at = range.start;
        while at < range.end {
            let walked = {
                let trans = btree_trans!(fs);
                let start = spos(inode, at, snapshot);
                let mut iter = BtreeIter::new(&trans, btree, start, BtreeIterFlags::empty());
                iter.for_each_max(&trans, pos(inode, range.end), |_, _, k| {
                    at = k.k.p.offset;
                    found.push((k.k.start_offset()..at, says(fs, btree, k)));
                    // The next key may be in a node that nobody needs and that cannot be read.
                    Ok(if at >= range.end {
                        ControlFlow::Break(())
                    } else {
                        ControlFlow::Continue(())
                    })
                })
            };
            let Err(e) = walked else {
                break;
            };
            if !says_node_unreadable(e) {
                return Err(failed(e));
            }
            // Where the walk went on: the keys sought end after @at.
            let from = spos(inode, at + 1, snapshot);
            let node = self.first_unreadable(btree, from).map_err(failed)?;
            let end = match node {
                Some((end, cause)) if is_lost_for(cause) => end,
                _ => return Err(failed(e)),
            };
            let end = unknown_to(end, inode, snapshot, range.end);
            // Never on an intact iterator; else the walk would not end.
            if end <= at {
                return Err(failed(e));
            }
            found.push((at..end, Says::Is(How::Unknown)));
            at = end;
        }
        Ok(found)
    }

    /// The end of the first node of @btree that cannot be read, of those with keys from @from on in its
    /// inode, and why reads of it failed.
    pub(crate) fn first_unreadable(
        &self,
        btree: Btree,
        from: Bpos,
    ) -> std::result::Result<Option<(Bpos, Option<Cause>)>, BchError> {
        let trans = btree_trans!(self.engine());
        let mut last = spos(from.inode, u64::MAX, u32::MAX);
        let mut first = None;
        // From the root down: a node below one that cannot be read cannot be asked for.
        for level in (0..BTREE_MAX_DEPTH).rev() {
            let mut iter =
                BtreeNodeIter::new(&trans, btree, from, 0, level, BtreeIterFlags::READ_ERRORS);
            let mut sound = None;
            let mut met = None;
            iter.for_each(&trans, |node| {
                let end = node.key().k.p;
                if node.flags.read_error(Relaxed) {
                    met = Some((end, self.node_unread(node.key())));
                    return Ok(ControlFlow::Break(()));
                }
                sound = Some(end);
                Ok(if end >= last {
                    ControlFlow::Break(())
                } else {
                    ControlFlow::Continue(())
                })
            })?;
            if met.is_some() {
                first = met;
                // One below a sound node before it comes first.
                match sound {
                    Some(end) => last = end,
                    None => break,
                }
            }
        }
        Ok(first)
    }
}

#[cfg(test)]
mod tests;
