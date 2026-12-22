// SPDX-License-Identifier: GPL-2.0-only
//! Whether the engine met damage on an open volume (docs/gaps.md G38). The engine drops or accepts
//! damaged btree data in memory and its reads go on with success, so its answers do not say it.
//! What does: its error counts by kind, each check of a btree node that fails among them, which
//! stay when the node leaves the cache and are compared here with those the disk had before the
//! open; the btrees it flagged as having lost data; and the filesystem's error flags.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::atomic::Ordering::Relaxed;

use bcachefs_kernel::data_structures::enum_array::ArrayEnum;
use bcachefs_kernel::format::{BTREE_ID_NR_MAX, Btree, Sb, SbFieldExt};
use bcachefs_kernel::fs::{Fs, FsFlag};
use bcachefs_kernel::sb::errors_format::{SbErrorId, SbFieldErrors, SbFieldErrorsV2};
use bcachefs_kernel::sb::members::sb_member;
use bcachefs_kernel::sb::members_format::MemberErrorType;
use bcachefs_kernel::util::Printbuf;

/// One thing known of the damage, for the log.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Sign {
    /// The btree of this name lost data: keys, a node or its root.
    LostBtree(&'static str),
    /// The engine counted an error of this name: `bset_bad_csum` is a btree node whose checksum is
    /// wrong, used all the same when there is no other copy.
    Error(&'static str),
    /// The filesystem's error flag of this name.
    Flag(&'static str),
}

impl fmt::Display for Sign {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Sign::LostBtree(name) => write!(f, "btree {name} lost data"),
            Sign::Error(name) => write!(f, "error {name}"),
            Sign::Flag(name) => write!(f, "flag {name}"),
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
    /// Met since the open, but after a read of the device failed, which explains it: a cable or an
    /// unplugged device. Not damage.
    Unread,
}

impl fmt::Display for Origin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Origin::Recorded => "damage recorded on the disk before the open",
            Origin::Found => "damage found while reading",
            Origin::Unread => "not read, the device failed",
        })
    }
}

/// What is known of a volume's damage. A sign once in it stays, under its first origin.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Damage {
    signs: BTreeMap<Sign, Origin>,
}

impl Damage {
    /// Whether there is damage: recorded or found.
    pub fn is_damaged(&self) -> bool {
        self.has(Origin::Recorded) || self.has(Origin::Found)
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
                Sign::Error(name) if IO_ERRORS.iter().any(|p| name.starts_with(p)) => {
                    Origin::Unread
                }
                Sign::Error(name) if CONTENT_ERRORS.iter().any(|p| name.starts_with(p)) => {
                    Origin::Found
                }
                _ if read_failed => Origin::Unread,
                _ => Origin::Found,
            };
            self.add(sign, origin);
        }
    }
}

/// The errors that are not signs: the superblock does not name a compression type or option that is
/// in use, and the engine adds it to its copy. Seen on sound images of other writers.
const NOT_DAMAGE: [SbErrorId; 2] = [
    SbErrorId::compression_opt_not_marked_in_sb,
    SbErrorId::compression_type_not_marked_in_sb,
];

/// How the names of the errors start that a device's failure to read makes, never damage.
const IO_ERRORS: [&str; 3] = ["blk_sts_", "data_read_io_err", "data_lost_device_removed"];

/// How the names of the errors start that only bytes a device did deliver make: damage, also after
/// another read failed. Any other may follow from what could not be read.
const CONTENT_ERRORS: [&str; 5] = [
    "bset_",
    "btree_node_bad_",
    "btree_node_bkey_",
    "data_read_csum_err",
    "data_decompress_err",
];

/// What the superblock said before the open changed the engine's copy of it.
#[derive(Debug, Clone, Default)]
pub(crate) struct Before {
    seq: u64,
    /// How often each kind of error had happened, ever: history, not damage.
    errors: BTreeMap<&'static str, u64>,
    /// The failed reads of each member, ever.
    read_errors: Vec<u64>,
    /// The damage it says it has.
    recorded: BTreeSet<Sign>,
}

/// The name of btree @id: the engine files keys of a btree that cannot be as `BTREE_ID_NR_MAX`.
fn btree_name(id: u32) -> &'static str {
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

    pub(crate) fn of(sb: &Sb) -> Before {
        let mut errors = BTreeMap::new();
        let mut count = |id: SbErrorId, nr: u64| {
            if let Some(name) = id.name() {
                *errors.entry(name).or_default() += nr;
            }
        };
        // Both sections, which the engine adds up (sb/errors.rs, to_cpu).
        for e in sb
            .field::<SbFieldErrorsV2>()
            .map_or(&[][..], |f| &f.entries)
        {
            count(e.v.id(), e.v.nr().into());
        }
        for e in sb.field::<SbFieldErrors>().map_or(&[][..], |f| &f.entries) {
            count(e.v.id(), e.v.nr());
        }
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
            errors,
            read_errors: (0..u32::from(sb.nr_devices))
                .map(|i| sb_member(sb, i).map_or(0, |m| m.errors[read].get()))
                .collect(),
            recorded,
        }
    }
}

/// The engine's error counts, from its own text: `Fs::errors` is not public.
/// A line is the error's name, its count and two times; one whose name this engine does not know
/// is the disk's, and is skipped.
fn parse_counts(text: &str) -> impl Iterator<Item = (&str, u64)> {
    text.lines().filter_map(|line| {
        let mut words = line.split_whitespace();
        Some((words.next()?, words.next()?.parse().ok()?))
    })
}

/// The watch over an open volume's damage.
pub(crate) struct Watch {
    before: Before,
    damage: Damage,
}

impl Watch {
    pub(crate) fn new(before: Before) -> Watch {
        let mut damage = Damage::default();
        for sign in &before.recorded {
            damage.add(sign.clone(), Origin::Recorded);
        }
        Watch { before, damage }
    }

    pub(crate) fn damage(&self) -> &Damage {
        &self.damage
    }

    /// What @fs, the volume's engine, knows now, added. Reads memory only.
    pub(crate) fn look(&mut self, fs: &Fs) {
        let mut now: BTreeSet<Sign> = lost_btrees(|b| fs.btree_lost_data(b)).collect();
        for (flag, name) in [
            (FsFlag::error, "error"),
            (FsFlag::topology_error, "topology_error"),
            (FsFlag::errors_not_fixed, "errors_not_fixed"),
        ] {
            if fs.flags.get(flag) {
                now.insert(Sign::Flag(name));
            }
        }
        let mut text = Printbuf::new();
        fs.errors_to_text(&mut text);
        for (name, nr) in parse_counts(text.as_str()) {
            let Some(name) = SbErrorId::ALL
                .iter()
                .filter(|id| !NOT_DAMAGE.contains(id))
                .filter_map(|id| id.name())
                .find(|n| *n == name)
            else {
                continue;
            };
            if nr > self.before.errors.get(name).copied().unwrap_or(0) {
                now.insert(Sign::Error(name));
            }
        }
        let read_failed = fs.members().any(|ca| {
            let before = self.before.read_errors.get(usize::from(ca.dev_idx));
            ca.errors[MemberErrorType::read].load(Relaxed) as u64 > before.copied().unwrap_or(0)
        });
        self.damage.merge(&self.before.recorded, now, read_failed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(signs: &[Sign]) -> BTreeSet<Sign> {
        signs.iter().cloned().collect()
    }

    #[test]
    fn what_the_disk_said_is_recorded_and_what_came_since_is_found() {
        let lost = Sign::LostBtree("inodes");
        let mut watch = Watch::new(Before {
            recorded: set(std::slice::from_ref(&lost)),
            ..Before::default()
        });
        assert!(watch.damage().is_damaged() && !watch.damage().has(Origin::Found));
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
    fn a_failed_read_is_not_damage_and_damage_stays() {
        let lost = Sign::LostBtree("extents");
        let flag = Sign::Flag("error");
        let io = Sign::Error("blk_sts_removed");
        let csum = Sign::Error("bset_bad_csum");
        let mut damage = Damage::default();
        assert!(!damage.is_damaged());
        damage.merge(&set(&[]), set(std::slice::from_ref(&io)), false);
        assert!(!damage.is_damaged() && damage.has(Origin::Unread));
        // Unplugged: the engine flags the btrees it could not read.
        damage.merge(&set(&[]), set(&[lost.clone(), io.clone()]), true);
        assert!(!damage.is_damaged());
        // Bytes the device did deliver, with a wrong checksum.
        damage.merge(&set(&[]), set(&[csum.clone(), io.clone()]), true);
        assert_eq!(damage.signs(Origin::Found).collect::<Vec<_>>(), [&csum]);
        assert!(
            damage
                .line(Origin::Unread)
                .ends_with("error blk_sts_removed")
        );

        let mut damage = Damage::default();
        damage.merge(&set(&[]), set(std::slice::from_ref(&flag)), false);
        damage.merge(&set(&[]), set(&[flag.clone(), lost]), true);
        assert_eq!(damage.signs(Origin::Found).collect::<Vec<_>>(), [&flag]);
    }

    #[test]
    fn the_engines_text_is_read_by_name_and_count() {
        let text = "bset_bad_csum            12   2026-12-22 10:00:00  2026-12-22 10:00:01\n\
                    (unknown error 999)      3    2026-12-22 10:00:00  2026-12-22 10:00:01\n";
        assert_eq!(
            parse_counts(text).collect::<Vec<_>>(),
            [("bset_bad_csum", 12)]
        );
        assert_eq!(parse_counts("").count(), 0);
        for name in IO_ERRORS.iter().chain(&CONTENT_ERRORS) {
            assert!(
                SbErrorId::ALL
                    .iter()
                    .filter_map(|id| id.name())
                    .any(|n| n.starts_with(name)),
                "{name}: no error of the engine starts so"
            );
        }
        assert_eq!(btree_name(BTREE_ID_NR_MAX), "(unknown)");
    }
}
