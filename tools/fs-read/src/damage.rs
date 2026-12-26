// SPDX-License-Identifier: GPL-2.0-only
//! Whether the answers of an open volume can be trusted (docs/gaps.md G38). An answer alone does
//! not say it. What does: the engine's error counts by kind, which stay when a node leaves the
//! cache; the btrees it flagged as having lost data, compared with those the disk named before the
//! open; the filesystem's error flags; and whether a read of a device failed, which is noted where
//! each one passes, at the block source.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::ops::Range;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use bcachefs_kernel::data_structures::enum_array::ArrayEnum;
use bcachefs_kernel::errcode::{BchError, Errcode};
use bcachefs_kernel::format::{BTREE_ID_NR_MAX, Btree, JsetEntryType, Sb, SbFieldExt};
use bcachefs_kernel::fs::{Fs, FsFlag};
use bcachefs_kernel::journal::read::entry_type;
use bcachefs_kernel::os::block_source::{BlockSource, IoCause, NamedSource, SourceError};
use bcachefs_kernel::sb::counters_format::PersistentCounter;
use bcachefs_kernel::sb::errors_format::SbErrorId;
use bcachefs_kernel::sb::members::sb_member;
use bcachefs_kernel::sb::members_format::MemberErrorType;
use bcachefs_kernel::util::Printbuf;

use crate::{Cause, Error};

/// Whether @e says that a btree node could not be used: its read failed, or what arrived is no such
/// node. Which of the two is not in it.
pub(crate) fn says_node_unreadable(e: BchError) -> bool {
    [
        Errcode::btree_node_read_err,
        Errcode::btree_node_read_error,
        Errcode::btree_node_validate_err,
    ]
    .into_iter()
    .any(|class| e.matches(class))
}

/// One thing known, for the log.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Sign {
    /// The btree of this name lost data: keys, a node or its root.
    LostBtree(&'static str),
    /// The engine counted an error of this name: `bset_bad_csum` is a btree node whose checksum is
    /// wrong.
    Error(&'static str),
    /// The filesystem's error flag of this name.
    Flag(&'static str),
    /// A read of a device failed.
    ReadFailed,
    /// A file or folder was refused as damaged, or a part of one.
    Refused,
    /// The data of a file is wrong, also when it is read again, or is marked as bad or lost.
    WrongData,
    /// A key of the index is of a snapshot that there is not.
    Stray,
    /// A part of the journal that the open replayed failed its checks: the engine counts no error for it.
    Journal,
}

impl Sign {
    /// Whether it speaks against the index: the names and folders, the inodes, where data is. A failed read
    /// alone does not, as it may be one of a file's data; one of a node leaves a sign of its own
    /// ([`Sign::LostBtree`]).
    fn is_of_index(&self) -> bool {
        match self {
            Sign::LostBtree(_) | Sign::Flag(_) | Sign::Refused | Sign::Stray | Sign::Journal => {
                true
            }
            Sign::Error(name) => !is_data_error(name),
            Sign::ReadFailed | Sign::WrongData => false,
        }
    }
}

impl fmt::Display for Sign {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Sign::LostBtree(name) => write!(f, "btree {name} lost data"),
            Sign::Error(name) => write!(f, "error {name}"),
            Sign::Flag(name) => write!(f, "flag {name}"),
            Sign::ReadFailed => f.write_str("a read failed"),
            Sign::Refused => f.write_str("a file or folder refused as damaged"),
            Sign::WrongData => f.write_str("the data of a file is wrong"),
            Sign::Stray => f.write_str("a key of a snapshot that there is not"),
            Sign::Journal => f.write_str("a part of the journal failed its checks"),
        }
    }
}

/// How a sign came to be known.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Origin {
    /// The disk said so before it was opened.
    Recorded,
    /// Met since the open.
    Found,
    /// Met since the open, and a failed read of the device explains it: a cable, an unplugged
    /// device or a bad sector. Not known to be damage.
    Unread,
    /// An error in a file's data, for the log only: the bytes may be right when they are read again. If
    /// they are not, the read fails and [`Sign::WrongData`] says so.
    Passing,
}

impl fmt::Display for Origin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Origin::Recorded => "damage recorded on the disk before the open",
            Origin::Found => "damage found while reading",
            Origin::Unread => "a read of the device failed, answers may be wrong",
            Origin::Passing => "errors in file data, by themselves no damage",
        })
    }
}

/// What the answers of a volume are worth, those given and those to come. From [`State::Unread`]
/// on, the answer of a call that succeeded may be incomplete or wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum State {
    /// Nothing met. Not a promise that the disk is healthy: what no call has read is not known.
    NothingMet,
    /// Something could not be read. The disk itself may be sound.
    Unread,
    /// The disk is damaged: recorded or found.
    Damaged,
}

/// What is known of a volume's damage. A sign once in it stays, under its first origin.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Damage {
    signs: BTreeMap<Sign, Origin>,
}

impl Damage {
    pub fn state(&self) -> State {
        self.state_of(|_| true)
    }

    /// As [`Self::state`], of the index alone: from [`State::Unread`] on a folder may miss entries. What
    /// was met only in the data of files does not count.
    pub fn index(&self) -> State {
        self.state_of(Sign::is_of_index)
    }

    /// The state that the signs which @count make.
    fn state_of(&self, count: impl Fn(&Sign) -> bool) -> State {
        let has = |origin| self.signs(origin).any(&count);
        if has(Origin::Recorded) || has(Origin::Found) {
            State::Damaged
        } else if has(Origin::Unread) {
            State::Unread
        } else {
            State::NothingMet
        }
    }

    /// Whether a sign came from @origin.
    pub fn has(&self, origin: Origin) -> bool {
        self.signs(origin).next().is_some()
    }

    /// The signs from @origin, sorted.
    pub fn signs(&self, origin: Origin) -> impl Iterator<Item = &Sign> {
        self.signs
            .iter()
            .filter(move |(_, o)| **o == origin)
            .map(|(s, _)| s)
    }

    /// The signs from @origin on one line, as the log has them.
    pub fn line(&self, origin: Origin) -> String {
        let signs: Vec<String> = self.signs(origin).map(Sign::to_string).collect();
        format!("{origin}: {}", signs.join(", "))
    }

    /// What a disk said of itself before it was opened.
    fn recorded(signs: &BTreeSet<Sign>) -> Damage {
        let recorded = |s: &Sign| (s.clone(), Origin::Recorded);
        Damage {
            signs: signs.iter().map(recorded).collect(),
        }
    }

    fn add(&mut self, sign: Sign, origin: Origin) {
        self.signs.entry(sign).or_insert(origin);
    }

    /// The signs in @now, seen on a volume that said @before when it was opened; @read_failed if a
    /// read of a device failed since.
    fn merge(&mut self, before: &BTreeSet<Sign>, now: BTreeSet<Sign>, read_failed: bool) {
        for sign in now {
            if before.contains(&sign) {
                continue;
            }
            let origin = match &sign {
                Sign::ReadFailed => Origin::Unread,
                Sign::Error(name) if is_device_error(name) => Origin::Unread,
                Sign::Error(name) if is_data_damage(name) => Origin::Passing,
                Sign::Error(name) if is_content_error(name) => Origin::Found,
                _ if read_failed => Origin::Unread,
                Sign::Error(name) if is_data_error(name) => Origin::Passing,
                _ => Origin::Found,
            };
            self.add(sign, origin);
        }
    }
}

/// The errors that are not signs: the superblock does not name a compression type or option that is
/// in use. No data is wrong.
const NOT_DAMAGE: [SbErrorId; 2] = [
    SbErrorId::compression_opt_not_marked_in_sb,
    SbErrorId::compression_type_not_marked_in_sb,
];

/// The kinds of error that only bytes a device did deliver make: damage, also after another read
/// failed. Decided for each kind the engine had at the pin of 2026-12-23, by where it is raised:
/// - a btree node's own checks (btree/read.rs, btree/validate.rs), of what it holds;
/// - a journal entry's (journal/validate.rs), and a key's (each type's `validate`);
/// - a data extent's checksum, and its decompression with a checksum that fits: damage only if the
///   bytes are wrong again when they are read again (`Volume::read_piece`).
///
/// Any other kind may follow from a failed read, and is damage only if none failed:
/// - the wrong node at a place (`btree_node_bad_magic`, `_seq`, `_btree`, `_level`, `_min_key`,
///   `_max_key`, `bset_bad_seq`): with the journal's newest entries unread an older state is seen,
///   whose nodes may be written over since;
/// - a bset of a journal entry that was never finished (`bset_blacklisted_journal_seq`,
///   `first_bset_...`) or of another version than the superblock's (`btree_node_bset_older_...`,
///   `_newer_...`): sound, met when the scan for btree nodes finds a node its parent or root was
///   unread for;
/// - what the recovery passes and the triggers compare between btrees (missing, wrong, stale,
///   unreachable), lost roots and nodes, missing journal entries, `data_read_io_err`;
/// - kinds this list shares with such a check, as `snapshot_state_bad`.
const CONTENT_ERRORS: &str = "
    bset_unknown_csum bset_bad_csum bset_past_end_of_btree_node bset_wrong_sector_offset
    bset_empty btree_node_data_missing btree_node_bset_after_end btree_node_unsupported_version
    btree_node_bad_format btree_node_bkey_past_bset_end btree_node_bkey_bad_format
    btree_node_bkey_bad_u64s btree_node_bkey_out_of_order
    jset_unsupported_version jset_unknown_csum jset_last_seq_newer_than_seq jset_past_bucket_end
    journal_entry_past_jset_end journal_entry_bkey_u64s_0 journal_entry_bkey_past_end
    journal_entry_bkey_bad_format journal_entry_btree_root_bad_size
    journal_entry_blacklist_bad_size journal_entry_blacklist_v2_bad_size
    journal_entry_blacklist_v2_start_past_end journal_entry_usage_bad_size
    journal_entry_data_usage_bad_size journal_entry_clock_bad_size journal_entry_clock_bad_rw
    journal_entry_dev_usage_bad_size journal_entry_dev_usage_bad_pad
    journal_entry_rewind_limit_bad_size journal_entry_rewind_bad_size
    journal_entry_datetime_bad_size journal_entry_btree_root_bad_level
    bkey_u64s_too_small bkey_invalid_type_for_btree bkey_extent_size_zero
    bkey_extent_size_greater_than_offset bkey_size_nonzero bkey_snapshot_nonzero
    bkey_snapshot_zero bkey_at_pos_max bkey_before_start_of_btree_node
    bkey_after_end_of_btree_node bkey_val_size_nonzero bkey_val_size_too_small
    alloc_v1_val_size_bad alloc_v2_unpack_error alloc_v3_unpack_error alloc_v4_val_size_bad
    alloc_key_data_type_bad alloc_key_empty_but_have_data alloc_key_dirty_sectors_0
    alloc_key_cached_inconsistency bucket_gens_val_size_bad backpointer_level_bad
    backpointer_dev_bad lru_entry_at_time_0 btree_ptr_val_too_big btree_ptr_v2_val_too_big
    btree_ptr_has_non_ptr extent_ptrs_invalid_entry extent_ptrs_no_ptrs extent_ptrs_too_many_ptrs
    extent_ptrs_redundant_crc extent_ptrs_redundant_stripe extent_ptrs_unwritten
    extent_ptrs_written_and_unwritten extent_reconcile_bad_pending extent_reconcile_bad_hipri
    extent_reconcile_bad_replicas ptr_after_last_bucket ptr_before_first_bucket
    ptr_spans_multiple_buckets ptr_cached_and_erasure_coded ptr_crc_uncompressed_size_too_small
    ptr_crc_uncompressed_size_too_big ptr_crc_uncompressed_size_mismatch
    ptr_crc_csum_type_unknown ptr_crc_compression_type_unknown ptr_crc_redundant
    ptr_crc_nonce_mismatch ptr_stripe_redundant extent_flags_not_at_start
    reservation_key_nr_replicas_invalid reflink_v_pos_bad stripe_pos_bad stripe_val_size_bad
    stripe_csum_granularity_bad stripe_sectors_zero snapshot_tree_pos_bad snapshot_pos_bad
    snapshot_parent_bad snapshot_children_not_normalized snapshot_child_duplicate
    snapshot_child_bad snapshot_skiplist_not_normalized snapshot_skiplist_bad
    snapshot_pad_nonzero subvol_pos_bad subvol_pad_nonzero inode_pos_inode_nonzero
    inode_pos_blockdev_range inode_alloc_cursor_inode_bad inode_str_hash_invalid
    inode_v3_fields_start_bad dirent_empty_name dirent_val_too_big dirent_name_too_long
    dirent_name_embedded_nul dirent_name_dot_or_dotdot dirent_name_has_slash dirent_to_itself
    quota_type_invalid xattr_val_size_too_small xattr_val_size_too_big xattr_invalid_type
    xattr_name_invalid_chars reflink_p_front_pad_bad btree_ptr_v2_min_key_bad
    btree_ptr_v2_written_0 subvol_snapshot_bad subvol_inode_bad alloc_key_io_time_bad
    accounting_key_junk_at_end accounting_key_replicas_nr_devs_0
    accounting_key_replicas_nr_required_bad accounting_key_replicas_devs_unsorted
    accounting_key_version_0 accounting_key_nr_counters_wrong dirent_cf_name_too_big
    dirent_stray_data_after_cf_name damage_entries_bad extent_ptrs_entry_past_end
    accounting_key_replicas_past_end alloc_v4_inline_backpointers inline_data_csum_type_bad
    reflink_p_idx_bad
    data_read_csum_err
    data_decompress_err_exceeded_max_encoded_extent data_decompress_err_lz4_old
    data_decompress_err_lz4 data_decompress_err_gzip data_decompress_err_gzip_size_mismatch
    data_decompress_err_zstd_src_len_bad data_decompress_err_zstd_size_mismatch
    data_decompress_err_zstd_corruption_detected data_decompress_err_zstd_checksum_wrong
    data_decompress_err_zstd_prefix_unknown data_decompress_err_zstd_src_size_wrong
    data_decompress_err_zstd_dst_size_too_small data_decompress_err_zstd_unknown
";

/// The kinds that say another node is at the place than the one looked for: only after a failed read in
/// the open, which reads the journal, can a sound disk have one.
const WRONG_NODE: [&str; 7] = [
    "btree_node_bad_magic",
    "btree_node_bad_seq",
    "btree_node_bad_btree",
    "btree_node_bad_level",
    "btree_node_bad_min_key",
    "btree_node_bad_max_key",
    "bset_bad_seq",
];

fn is_content_error(name: &str) -> bool {
    CONTENT_ERRORS.split_whitespace().any(|n| n == name)
}

/// The kinds that say a device failed to read: what the block layer answered, or that the device
/// was removed. Never damage by themselves.
fn is_device_error(name: &str) -> bool {
    name.starts_with("blk_sts_") || name == "data_lost_device_removed"
}

/// The sense key of a device that cannot read its medium (SPC, MEDIUM ERROR).
const SENSE_MEDIUM_ERROR: u8 = 0x3;

/// Why the device failed a read with @e. An error that says neither is [`Cause::Other`].
fn device_cause(e: &SourceError) -> Cause {
    match e {
        SourceError::Gone => Cause::Gone,
        SourceError::Io(IoCause::Sense {
            key: SENSE_MEDIUM_ERROR,
            ..
        }) => Cause::Medium,
        _ => Cause::Other,
    }
}

/// How much had happened when a call began: [`FailedReads::since`], [`Watch::data_damaged_since`],
/// [`Watch::nodes_damaged`].
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Mark {
    failed: u64,
    medium: u64,
    data_damaged: u64,
    nodes_damaged: u64,
    nodes_wrong: u64,
}

/// Why reads failed that failed for @a and for @b: a bad medium only if both did.
pub(crate) fn worse(a: Cause, b: Cause) -> Cause {
    if a == Cause::Medium { b } else { a }
}

#[derive(Debug, Default)]
struct Failures {
    /// The source's number and the bytes asked for, and why it failed there: a bad medium only if
    /// that was all.
    places: BTreeMap<(usize, u64, u64), Cause>,
    /// How many failed, and how many of them on a bad medium.
    failed: u64,
    medium: u64,
    /// The last one's error; the first `Gone`, which stays.
    last: Option<SourceError>,
}

/// The reads of block sources that failed.
#[derive(Debug, Default)]
pub(crate) struct FailedReads(Mutex<Failures>);

impl FailedReads {
    fn lock(&self) -> MutexGuard<'_, Failures> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn add(&self, source: usize, offset: u64, len: usize, e: &SourceError) {
        let mut reads = self.lock();
        let end = offset.saturating_add(len as u64);
        let cause = device_cause(e);
        let place = reads.places.entry((source, offset, end));
        place
            .and_modify(|was| *was = worse(*was, cause))
            .or_insert(cause);
        reads.failed += 1;
        reads.medium += u64::from(cause == Cause::Medium);
        if reads.last != Some(SourceError::Gone) {
            reads.last = Some(e.clone());
        }
    }

    /// Whether one failed.
    pub(crate) fn any(&self) -> bool {
        self.lock().failed != 0
    }

    /// Now, as the beginning of a call: the failed reads only.
    pub(crate) fn mark(&self) -> Mark {
        let reads = self.lock();
        Mark {
            failed: reads.failed,
            medium: reads.medium,
            ..Mark::default()
        }
    }

    /// How many failed, and the last one's error.
    pub(crate) fn seen(&self) -> (u64, Option<SourceError>) {
        let reads = self.lock();
        (reads.failed, reads.last.clone())
    }

    /// The places where one failed.
    fn places(&self) -> u64 {
        self.lock().places.len() as u64
    }

    /// Why reads failed since @begin, and the last one's error: a bad medium only if that was all, as
    /// what is known of a bad sector says nothing of a device that did not answer.
    pub(crate) fn since(&self, begin: Mark) -> Option<(Cause, SourceError)> {
        let reads = self.lock();
        let failed = reads.failed - begin.failed;
        let last = reads.last.clone().filter(|_| failed != 0)?;
        let cause = match device_cause(&last) {
            Cause::Medium if reads.medium - begin.medium != failed => Cause::Other,
            cause => cause,
        };
        Some((cause, last))
    }

    /// Whether one of @source failed that had a byte of @range.
    pub(crate) fn over(&self, source: usize, range: &Range<u64>) -> bool {
        self.cause_over(source, range).is_some()
    }

    /// Why those of @source failed that had a byte of @range: a bad medium only if that was all.
    pub(crate) fn cause_over(&self, source: usize, range: &Range<u64>) -> Option<Cause> {
        let reads = self.lock();
        reads
            .places
            .range((source, 0, 0)..(source, range.end, 0))
            .filter(|((_, _, end), _)| *end > range.start)
            .map(|(_, cause)| *cause)
            .reduce(worse)
    }

    /// Why any failed: a bad medium only if that was all.
    fn cause(&self) -> Option<Cause> {
        self.lock().places.values().copied().reduce(worse)
    }
}

/// The block source of this @number, whose failed reads are noted in @failed.
struct Noted {
    source: Arc<dyn BlockSource>,
    number: usize,
    failed: Arc<FailedReads>,
}

impl BlockSource for Noted {
    fn size(&self) -> u64 {
        self.source.size()
    }

    fn logical_block_size(&self) -> u32 {
        self.source.logical_block_size()
    }

    fn read_at(&self, offset: u64, buf: &mut [u8]) -> Result<(), SourceError> {
        let read = self.source.read_at(offset, buf);
        // A range outside the device is a wrong pointer, not a failure of the device.
        match &read {
            Ok(()) | Err(SourceError::OutOfRange { .. }) => {}
            Err(e) => self.failed.add(self.number, offset, buf.len(), e),
        }
        read
    }
}

/// @devs, and what notes the reads of them that fail, by their place in @devs.
pub(crate) fn noted(devs: &[NamedSource]) -> (Vec<NamedSource>, Arc<FailedReads>) {
    let failed = Arc::new(FailedReads::default());
    let noted = devs.iter().enumerate().map(|(number, dev)| NamedSource {
        name: dev.name.clone(),
        source: Arc::new(Noted {
            source: Arc::clone(&dev.source),
            number,
            failed: Arc::clone(&failed),
        }),
    });
    (noted.collect(), failed)
}

/// What the superblock said before the open changed the engine's copy of it.
#[derive(Debug, Clone, Default)]
pub(crate) struct Before {
    seq: u64,
    /// The failed reads of each member, ever.
    read_errors: Vec<u64>,
    /// The damage it says it has.
    recorded: BTreeSet<Sign>,
}

/// The name of btree @id: the engine files keys of a btree that cannot be as `BTREE_ID_NR_MAX`.
pub(crate) fn btree_name(id: u32) -> &'static str {
    Btree(id).name().unwrap_or("(unknown)")
}

/// The btrees @lost says lost data, as signs.
fn lost_btrees(lost: impl Fn(Btree) -> bool) -> impl Iterator<Item = Sign> {
    (0..=BTREE_ID_NR_MAX)
        .filter(move |&id| lost(Btree(id)))
        .map(|id| Sign::LostBtree(btree_name(id)))
}

impl Before {
    /// The newest of @members, the superblocks of one filesystem: the one the open takes.
    pub(crate) fn newest(members: impl Iterator<Item = Before>) -> Before {
        members
            .reduce(|a, b| if b.seq > a.seq { b } else { a })
            .unwrap_or_default()
    }

    pub(crate) fn damage(&self) -> Damage {
        Damage::recorded(&self.recorded)
    }

    pub(crate) fn of(sb: &Sb) -> Before {
        let read = MemberErrorType::read.0 as usize;
        let mut recorded = BTreeSet::new();
        if let Some(ext) = sb.field::<SbFieldExt>() {
            let lost = ext.btrees_lost_data();
            recorded.extend(lost_btrees(|b| lost.has(b)));
        }
        if sb.has_errors() {
            recorded.insert(Sign::Flag("error"));
        }
        if sb.has_topology_errors() {
            recorded.insert(Sign::Flag("topology_error"));
        }
        Before {
            seq: sb.seq.get(),
            read_errors: (0..u32::from(sb.nr_devices))
                .map(|i| sb_member(sb, i).map_or(0, |m| m.errors[read].get()))
                .collect(),
            recorded,
        }
    }
}

/// The kinds in the engine's error counts and how often each was met, from its own text:
/// `Fs::errors` is not public. A line is the error's name, its count and two times.
fn counted(text: &str) -> impl Iterator<Item = (SbErrorId, u64)> {
    text.lines().filter_map(|line| {
        let mut words = line.split_whitespace();
        let name = words.next()?;
        let mut ids = SbErrorId::ALL.iter();
        let id = ids.find(|id| id.name() == Some(name)).copied()?;
        // A line is a sign also if its count is none.
        let nr = words.next().and_then(|n| n.parse().ok()).unwrap_or(1);
        Some((id, nr))
    })
}

/// Whether the error @name is about a file's data, not about what leads to it: the read that meets
/// one fails, or another copy was good.
fn is_data_error(name: &str) -> bool {
    name.starts_with("data_") || is_device_error(name)
}

/// Whether the error @name says that a file's data arrived and is wrong, no other copy being good. The
/// read that meets one may fail with an error that does not say it, `data_read_io_err`. Not a
/// decompressor that was not set up, which is counted as unknown.
fn is_data_damage(name: &str) -> bool {
    is_data_error(name) && is_content_error(name)
}

/// The btrees that hold something on every filesystem ever written: the root directory's inode, its
/// lost+found, and subvolume 1 with its snapshot.
const NEVER_EMPTY: [Btree; 4] = [
    Btree::inodes,
    Btree::dirents,
    Btree::subvolumes,
    Btree::snapshots,
];

/// The btrees of [`NEVER_EMPTY`] that are without the root they must have, with nothing recorded.
/// A btree is without a root until its first node is written, all its keys in the
/// journal: such a one is not lost.
pub(crate) fn rootless(fs: &Fs) -> Vec<Btree> {
    if fs.flags.get(FsFlag::new_fs) {
        return Vec::new();
    }
    let (mut leaves, mut above) = (BTreeSet::new(), BTreeSet::new());
    if let Some(journal) = fs.journal_keys_get() {
        for (_, jset) in journal.value().replays() {
            for e in jset.start.iter() {
                if entry_type(e) == JsetEntryType::btree_keys && e.u64s() != 0 {
                    let keys = if e.level == 0 {
                        &mut leaves
                    } else {
                        &mut above
                    };
                    keys.insert(u32::from(e.btree_id));
                }
            }
        }
    }
    let no_root = |b: &Btree| fs.btree_id_root(b.0).is_none_or(|root| root.is_fake());
    let lost = |b: &Btree| no_root(b) && (!leaves.contains(&b.0) || above.contains(&b.0));
    NEVER_EMPTY.into_iter().filter(lost).collect()
}

/// The watch over an open volume's damage.
pub(crate) struct Watch {
    before: Before,
    /// The failed reads of its block sources; none if the engine opened a path itself, whose own
    /// counts of failed reads are asked then.
    failed: Option<Arc<FailedReads>>,
    /// The btrees that lost their root with nothing recorded ([`rootless`]).
    rootless: Vec<Btree>,
    /// How many errors the engine had thrown, and how often it had read data again, when its counts
    /// were last read.
    thrown: Option<u64>,
    /// How many of them were not about a file's data.
    met: u64,
    /// How many of them said that a file's data is wrong ([`is_data_damage`]).
    data_damaged: u64,
    /// How many of them only a btree node's or key's wrong bytes make.
    nodes_damaged: u64,
    /// How many of them are of [`WRONG_NODE`].
    nodes_wrong: u64,
    /// Whether a read had failed when the open ended; none before the first [`Self::look`], which is
    /// the open's.
    open_failed: Option<bool>,
    damage: Damage,
}

impl Watch {
    pub(crate) fn new(
        before: Before,
        failed: Option<Arc<FailedReads>>,
        rootless: Vec<Btree>,
    ) -> Watch {
        let damage = before.damage();
        Watch {
            before,
            failed,
            rootless,
            thrown: None,
            met: 0,
            data_damaged: 0,
            nodes_damaged: 0,
            nodes_wrong: 0,
            open_failed: None,
            damage,
        }
    }

    pub(crate) fn damage(&self) -> &Damage {
        &self.damage
    }

    /// What @fs, the volume's engine, knows now, added. Reads memory only.
    pub(crate) fn look(&mut self, fs: &Fs) {
        let lost = |b| fs.btree_lost_data(b) || self.rootless.contains(&b);
        let mut now: BTreeSet<Sign> = lost_btrees(lost).collect();
        for (flag, name) in [
            (FsFlag::error, "error"),
            (FsFlag::topology_error, "topology_error"),
            (FsFlag::errors_not_fixed, "errors_not_fixed"),
        ] {
            if fs.flags.get(flag) {
                now.insert(Sign::Flag(name));
            }
        }
        // The counts are text, a line for each kind of error met. A check that fails throws an error
        // once it is counted, or before the call that met it returns, so they are read only when one
        // was thrown since, or a file's data was read again, which throws none if it is right then; the
        // number is taken first, for what comes meanwhile.
        let thrown = fs.counter_read(PersistentCounter::error_throw)
            + fs.counter_read(PersistentCounter::data_read_retry);
        if self.thrown.replace(thrown) != Some(thrown) {
            let errors = new_errors(fs);
            let met = errors.iter().filter(|(name, _)| !is_data_error(name));
            self.met = met.map(|(_, nr)| nr).sum();
            let damaged = errors.iter().filter(|(name, _)| is_data_damage(name));
            self.data_damaged = damaged.map(|(_, nr)| nr).sum();
            let of_nodes = |name| is_content_error(name) && !is_data_error(name);
            let damaged = errors.iter().filter(|(name, _)| of_nodes(name));
            self.nodes_damaged = damaged.map(|(_, nr)| nr).sum();
            let wrong = errors.iter().filter(|(name, _)| WRONG_NODE.contains(name));
            self.nodes_wrong = wrong.map(|(_, nr)| nr).sum();
            now.extend(errors.into_iter().map(|(name, _)| Sign::Error(name)));
        }
        // Last: a failed read comes before its signs.
        let read_failed = self.read_failed(fs);
        self.open_failed.get_or_insert(read_failed);
        if read_failed {
            now.insert(Sign::ReadFailed);
        }
        self.damage.merge(&self.before.recorded, now, read_failed);
    }

    /// A number that rises with each error that may touch answers already judged.
    pub(crate) fn errors(&self) -> u64 {
        self.met + self.failed.as_ref().map_or(0, |f| f.places())
    }

    /// Where a call begins. The errors are those of the last [`Self::look`], after the call before.
    pub(crate) fn mark(&self) -> Mark {
        let reads = self.failed.as_ref().map(|f| f.mark()).unwrap_or_default();
        Mark {
            data_damaged: self.data_damaged,
            nodes_damaged: self.nodes_damaged,
            nodes_wrong: self.nodes_wrong,
            ..reads
        }
    }

    /// Whether a file's data was found wrong since @begin, as far as looked.
    pub(crate) fn data_damaged_since(&self, begin: Mark) -> bool {
        self.data_damaged > begin.data_damaged
    }

    /// Whether @e, of a call that began at @begin and in which no read of a device failed, says that a
    /// btree node arrived and is wrong. The roots are read by the open only; any other node may be one
    /// met before, whose failed read is then the reason.
    pub(crate) fn nodes_damaged(&self, fs: &Fs, begin: Mark, e: BchError) -> bool {
        let root = e.matches(Errcode::btree_node_read_error);
        let open_failed = self.open_failed.unwrap_or(false);
        let failed = if root {
            open_failed
        } else {
            self.read_failed(fs)
        };
        let arrived = self.nodes_damaged > begin.nodes_damaged
            || (self.nodes_wrong > begin.nodes_wrong && !open_failed);
        says_node_unreadable(e) && (arrived || !failed)
    }

    /// The call that ended with @e, noted: a refusal as damaged is damage, whatever the engine
    /// counted, and data that could not be read is unread. @node: a wrong btree node is why, not a file's
    /// data.
    pub(crate) fn call_failed(&mut self, e: &Error, node: bool) {
        if e.cause() == Cause::Damaged && node {
            self.refused();
        } else if e.cause() == Cause::Damaged {
            self.data_wrong();
        } else if e
            .engine_error()
            .is_some_and(|e| e.matches(Errcode::data_read))
        {
            self.damage.add(Sign::ReadFailed, Origin::Unread);
        }
    }

    /// A file or folder was refused as damaged.
    pub(crate) fn refused(&mut self) {
        self.damage.add(Sign::Refused, Origin::Found);
    }

    /// The data of a file is wrong or marked as lost: nothing against the index.
    pub(crate) fn data_wrong(&mut self) {
        self.damage.add(Sign::WrongData, Origin::Found);
    }

    pub(crate) fn stray(&mut self) {
        self.damage.add(Sign::Stray, Origin::Found);
    }

    pub(crate) fn journal_wrong(&mut self) {
        self.damage.add(Sign::Journal, Origin::Found);
    }

    pub(crate) fn failed(&self) -> Option<&FailedReads> {
        self.failed.as_deref()
    }

    pub(crate) fn rootless(&self) -> &[Btree] {
        &self.rootless
    }

    /// Why reads of the volume failed, ever: a bad medium only if that was all, and known only of
    /// block sources.
    pub(crate) fn why_reads_failed(&self, fs: &Fs) -> Option<Cause> {
        match &self.failed {
            Some(failed) => failed.cause(),
            None => self.read_failed(fs).then_some(Cause::Other),
        }
    }

    pub(crate) fn read_failed(&self, fs: &Fs) -> bool {
        match &self.failed {
            Some(failed) => failed.any(),
            None => fs.members().any(|ca| {
                let before = self.before.read_errors.get(usize::from(ca.dev_idx));
                ca.errors[MemberErrorType::read].load(Relaxed) as u64 > before.copied().unwrap_or(0)
            }),
        }
    }
}

/// The kinds of error the engine met since the open, and how often. Its counts start at none, without
/// those of the superblock, the disk's history, so there is none to take off. The damage test opens
/// a disk with a history: were it loaded, that would show it as damage.
fn new_errors(fs: &Fs) -> Vec<(&'static str, u64)> {
    let mut text = Printbuf::new();
    fs.errors_to_text(&mut text);
    counted(text.as_str())
        .filter(|(id, _)| !NOT_DAMAGE.contains(id))
        .filter_map(|(id, nr)| Some((id.name()?, nr)))
        .collect()
}

#[cfg(test)]
mod tests {
    use bcachefs_kernel::os::block_source::check_range;

    use super::*;

    fn set(signs: &[Sign]) -> BTreeSet<Sign> {
        signs.iter().cloned().collect()
    }

    #[test]
    fn what_the_disk_said_is_recorded_and_what_came_since_is_found() {
        let lost = Sign::LostBtree("inodes");
        let before = Before {
            recorded: set(std::slice::from_ref(&lost)),
            ..Before::default()
        };
        let mut watch = Watch::new(before, None, Vec::new());
        assert_eq!(watch.damage().state(), State::Damaged);
        assert!(!watch.damage().has(Origin::Found));
        let csum = Sign::Error("bset_bad_csum");
        let recorded = watch.before.recorded.clone();
        watch
            .damage
            .merge(&recorded, set(&[lost.clone(), csum.clone()]), false);
        let damage = watch.damage();
        assert_eq!(damage.signs(Origin::Recorded).collect::<Vec<_>>(), [&lost]);
        assert_eq!(damage.signs(Origin::Found).collect::<Vec<_>>(), [&csum]);
        assert_eq!(
            damage.line(Origin::Found),
            "damage found while reading: error bset_bad_csum"
        );
        assert!(Origin::Recorded.to_string().contains("before the open"));
    }

    #[test]
    fn a_failed_read_is_neither_nothing_nor_damage_and_damage_stays() {
        let lost = Sign::LostBtree("extents");
        let flag = Sign::Flag("error");
        let io = Sign::Error("blk_sts_removed");
        let missing = Sign::Error("btree_node_data_missing");
        let blacklisted = Sign::Error("bset_blacklisted_journal_seq");
        let failed = Sign::ReadFailed;
        let mut damage = Damage::default();
        assert_eq!(damage.state(), State::NothingMet);
        damage.merge(&set(&[]), set(std::slice::from_ref(&failed)), true);
        assert_eq!(damage.state(), State::Unread);
        // The engine flags the btrees it could not read, and scans for their nodes.
        damage.merge(&set(&[]), set(&[lost.clone(), io.clone()]), true);
        damage.merge(&set(&[]), set(&[blacklisted, failed]), true);
        assert_eq!(damage.state(), State::Unread);
        // Bytes the device did deliver, that are not what was written.
        for wrong in [&missing, &Sign::Error("bset_bad_csum")] {
            let mut damage = damage.clone();
            damage.merge(&set(&[]), set(&[wrong.clone(), io.clone()]), true);
            assert_eq!(damage.state(), State::Damaged, "{wrong}");
            assert_eq!(damage.signs(Origin::Found).collect::<Vec<_>>(), [wrong]);
        }
        assert!(
            damage.line(Origin::Unread).ends_with(
                "error blk_sts_removed, error bset_blacklisted_journal_seq, a read failed"
            )
        );

        let mut damage = Damage::default();
        damage.merge(&set(&[]), set(std::slice::from_ref(&io)), false);
        assert_eq!(damage.state(), State::Unread);
        damage.merge(&set(&[]), set(std::slice::from_ref(&flag)), false);
        damage.merge(&set(&[]), set(&[flag.clone(), lost]), true);
        assert_eq!(damage.signs(Origin::Found).collect::<Vec<_>>(), [&flag]);
    }

    #[test]
    fn an_error_in_file_data_is_no_damage_until_the_file_is_refused() {
        let wrong = Sign::Error("data_read_csum_err");
        let recovered = Sign::Error("data_read_csum_err_recovered");
        let decompress = Sign::Error("data_decompress_err_lz4");
        let io = Sign::Error("data_read_io_err");
        let mut watch = Watch::new(Before::default(), None, Vec::new());
        let now = set(&[wrong, recovered, decompress, io]);
        watch.damage.merge(&set(&[]), now, false);
        assert_eq!(watch.damage().state(), State::NothingMet);
        assert_eq!(watch.damage().signs(Origin::Passing).count(), 4);
        let failed = |e: Errcode| Error::engine("read", e.into());
        watch.call_failed(&failed(Errcode::btree_node_read_error), false);
        assert_eq!(watch.damage().state(), State::NothingMet);
        watch.call_failed(&failed(Errcode::data_read_io_err), false);
        assert_eq!(watch.damage().state(), State::Unread);
        assert_eq!(watch.damage().index(), State::NothingMet);
        for e in [Errcode::extent_poisoned, Errcode::key_type_error] {
            let mut watch = Watch::new(Before::default(), None, Vec::new());
            watch.call_failed(&failed(e), false);
            assert_eq!(watch.damage().state(), State::Damaged, "{e:?}");
            assert!(watch.damage().has(Origin::Found));
            assert_eq!(watch.damage().index(), State::NothingMet, "{e:?}");
        }
    }

    #[test]
    fn only_what_is_not_a_files_data_speaks_against_the_index() {
        let of = |sign: &Sign, read_failed| {
            let mut damage = Damage::default();
            damage.merge(&set(&[]), set(std::slice::from_ref(sign)), read_failed);
            (damage.state(), damage.index())
        };
        let lost = Sign::LostBtree("dirents");
        let unverified = Sign::Error("bset_bad_csum");
        for sign in [
            &lost,
            &unverified,
            &Sign::Flag("error"),
            &Sign::Refused,
            &Sign::Stray,
            &Sign::Journal,
        ] {
            let both = (State::Damaged, State::Damaged);
            assert_eq!(of(sign, false), both, "{sign}");
        }
        assert_eq!(of(&lost, true), (State::Unread, State::Unread));
        for sign in [Sign::ReadFailed, Sign::Error("blk_sts_medium")] {
            let is = (State::Unread, State::NothingMet);
            assert_eq!(of(&sign, true), is, "{sign}");
        }
        let wrong = of(&Sign::WrongData, false);
        assert_eq!(wrong, (State::Damaged, State::NothingMet));
        assert_eq!(Damage::recorded(&set(&[lost])).index(), State::Damaged);

        let mut watch = Watch::new(Before::default(), None, Vec::new());
        let e = Error::engine("read", Errcode::btree_node_read_error.into()).met(true, None);
        watch.call_failed(&e, true);
        assert_eq!(watch.damage().index(), State::Damaged);
    }

    /// Fails reads at 4096, and those outside it as a source does.
    struct Bad;

    impl BlockSource for Bad {
        fn size(&self) -> u64 {
            8192
        }

        fn logical_block_size(&self) -> u32 {
            512
        }

        fn read_at(&self, offset: u64, buf: &mut [u8]) -> Result<(), SourceError> {
            check_range(self.size(), offset, buf.len())?;
            if offset == 4096 {
                return Err(SourceError::Timeout);
            }
            Ok(())
        }
    }

    #[test]
    fn a_sources_failed_read_is_noted_and_one_outside_it_is_not() {
        let dev = NamedSource {
            name: c"bad".into(),
            source: Arc::new(Bad),
        };
        let (devs, failed) = noted(&[dev]);
        let source = &devs[0].source;
        assert_eq!((source.size(), source.logical_block_size()), (8192, 512));
        let mut buf = [0; 512];
        assert!(source.read_at(0, &mut buf).is_ok());
        assert!(source.read_at(8192, &mut buf).is_err());
        assert!(!failed.any());
        assert_eq!(source.read_at(4096, &mut buf), Err(SourceError::Timeout));
        assert!(source.read_at(0, &mut buf).is_ok() && failed.any());
        for (source, range, over) in [
            (0, 4096..4097, true),
            (0, 0..8192, true),
            (0, 4607..5000, true),
            (0, 4608..8192, false),
            (0, 0..4096, false),
            (1, 4096..4097, false),
        ] {
            assert_eq!(failed.over(source, &range), over, "{source}: {range:?}");
        }
    }

    #[test]
    fn a_place_is_bad_only_if_nothing_else_was_said_of_it() {
        let medium = SourceError::Io(IoCause::Sense {
            key: SENSE_MEDIUM_ERROR,
            asc: 0x11,
            ascq: 0,
        });
        let failed = FailedReads::default();
        assert_eq!(failed.cause(), None);
        failed.add(0, 0, 512, &medium);
        failed.add(0, 512, 512, &medium);
        failed.add(1, 0, 512, &medium);
        assert_eq!(failed.cause_over(0, &(0..1024)), Some(Cause::Medium));
        assert_eq!(failed.cause_over(0, &(1024..2048)), None);
        assert_eq!(failed.cause(), Some(Cause::Medium));
        // The same place again, before and after it.
        failed.add(0, 512, 512, &SourceError::Timeout);
        failed.add(0, 512, 512, &medium);
        failed.add(1, 0, 512, &SourceError::Gone);
        assert_eq!(failed.cause_over(0, &(0..512)), Some(Cause::Medium));
        assert_eq!(failed.cause_over(0, &(0..513)), Some(Cause::Other));
        assert_eq!(failed.cause_over(1, &(0..1)), Some(Cause::Gone));
        assert!(failed.cause().is_some_and(|cause| cause != Cause::Medium));
    }

    #[test]
    fn why_a_read_failed_is_what_the_device_said_in_the_call() {
        let sense = |key| {
            SourceError::Io(IoCause::Sense {
                key,
                asc: 0x11,
                ascq: 0,
            })
        };
        let (medium, hardware) = (sense(SENSE_MEDIUM_ERROR), sense(0x4));
        let gone = SourceError::Gone;
        let os = SourceError::Io(IoCause::Os(5));
        // What failed before the call, what in it, and the cause.
        for (before, during, cause) in [
            (vec![], vec![], None),
            (vec![&medium, &os], vec![], None),
            (vec![], vec![&medium], Some(Cause::Medium)),
            (vec![&os], vec![&medium, &medium], Some(Cause::Medium)),
            (vec![], vec![&medium, &os], Some(Cause::Other)),
            (vec![], vec![&os, &medium], Some(Cause::Other)),
            (vec![], vec![&SourceError::Timeout], Some(Cause::Other)),
            (vec![], vec![&SourceError::Refused], Some(Cause::Other)),
            (vec![], vec![&hardware], Some(Cause::Other)),
            (vec![&medium], vec![&gone], Some(Cause::Gone)),
            (vec![], vec![&gone, &os], Some(Cause::Gone)),
        ] {
            let failed = Arc::new(FailedReads::default());
            let watch = Watch::new(Before::default(), Some(Arc::clone(&failed)), Vec::new());
            before.iter().for_each(|e| failed.add(0, 0, 512, e));
            let begin = watch.mark();
            during.iter().for_each(|e| failed.add(0, 0, 512, e));
            let since = failed.since(begin).map(|(cause, _)| cause);
            assert_eq!(since, cause, "{before:?}, then {during:?}");
        }
    }

    #[test]
    fn data_that_arrived_wrong_is_told_from_data_that_did_not_arrive() {
        for name in ["data_read_csum_err", "data_decompress_err_zstd_unknown"] {
            assert!(is_data_damage(name), "{name}");
        }
        for name in [
            "data_read_csum_err_recovered",
            "data_read_io_err_recovered",
            "data_decompress_err_unknown",
            "data_read_io_err",
            "blk_sts_ioerr",
            "bset_bad_csum",
        ] {
            assert!(!is_data_damage(name), "{name}");
        }
    }

    #[test]
    fn every_kind_of_error_is_decided() {
        // A new kind at a new pin: decide it (CONTENT_ERRORS), then change the number.
        assert_eq!(SbErrorId::ALL.len(), 448);
        for name in CONTENT_ERRORS.split_whitespace() {
            assert!(
                SbErrorId::ALL.iter().any(|id| id.name() == Some(name)),
                "{name}: no error of the engine"
            );
            assert!(!is_device_error(name), "{name}: in both lists");
        }
    }

    #[test]
    fn only_errors_beside_the_data_touch_what_was_judged() {
        for name in [
            "data_read_csum_err",
            "data_decompress_err_lz4",
            "blk_sts_ioerr",
        ] {
            assert!(is_data_error(name), "{name}");
        }
        for name in ["bset_bad_csum", "btree_node_read_err", "inode_unpack_error"] {
            assert!(!is_data_error(name), "{name}");
        }
    }

    #[test]
    fn the_engines_text_is_read_by_name() {
        let text = "bset_bad_csum            12   2026-12-22 10:00:00  2026-12-22 10:00:01\n\
                    (unknown error 999)      3    2026-12-22 10:00:00  2026-12-22 10:00:01\n";
        assert_eq!(
            counted(text).collect::<Vec<_>>(),
            [(SbErrorId::bset_bad_csum, 12)]
        );
        assert_eq!(counted("").count(), 0);
        assert_eq!(btree_name(BTREE_ID_NR_MAX), "(unknown)");
    }
}
