// SPDX-License-Identifier: GPL-2.0-only
//! The files and folders of each disk that were refused or not completely read (docs/agents/plan-damage.md,
//! section 6), kept until the process ends. Never the whole truth: what no app asked for is not in it.
//! What it holds is bounded, as the names and their number are the disk's; the bounds and what is
//! counted beyond them: docs/agents/choices.md, 2026-12-24 (damage-d4).

use std::cmp::Reverse;
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use abfs_android_glue::{Priority, log};
use abfs_fs_read::{Cause, DoubtKind, SubvolInum};

use crate::error::{AppError, Kind};
use crate::id::uuid_text;
use crate::state::{Disk, DiskState};

/// The most files and folders a list holds, and how many of these places only what is
/// [`Entry::serious`] gets.
const ENTRIES_MAX: usize = 100_000;
const ENTRIES_RESERVED: usize = 25_000;
/// The same for the bytes of all paths of a list: an entry beyond them has none.
const PATHS_MAX: usize = 4 << 20;
const PATHS_RESERVED: usize = 1 << 20;
/// The most lists kept of disks that are closed.
const CLOSED_MAX: usize = 8;

/// What an entry is of, in the order of the list: what was lost, then what was only skipped.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum What {
    /// Listed without some of its entries, or not at all.
    Folder,
    /// Not opened, or a read of it failed.
    File,
}

/// A file or folder that was refused or not completely read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub inum: SubvolInum,
    pub what: What,
    /// From the root on if it begins with `/`; else what is above it is not known. As the disk has
    /// it, so it may hold any character. None: not known, or no room for it.
    pub path: Option<String>,
    /// Why, the worst met: of it [`Entry::doubt`] says what it is counted as.
    pub kind: Kind,
    pub cause: Cause,
    /// The bytes that are missing; None: not known.
    pub missing: Option<u64>,
}

impl Entry {
    /// @inum at @path, for the failure @e.
    pub(crate) fn new(what: What, inum: SubvolInum, path: Option<String>, e: &AppError) -> Entry {
        Entry {
            inum,
            what,
            path,
            kind: e.kind,
            cause: e.cause,
            missing: None,
        }
    }

    /// Any failure that says nothing of the disk's content is [`DoubtKind::Unread`]: not damage.
    pub fn doubt(&self) -> DoubtKind {
        match self.kind {
            Kind::Damaged => DoubtKind::Damaged,
            Kind::Unverified => DoubtKind::Unverified,
            _ => DoubtKind::Unread,
        }
    }

    fn serious(&self) -> bool {
        self.what == What::Folder || self.doubt() == DoubtKind::Damaged
    }

    fn path_len(&self) -> usize {
        self.path.as_ref().map_or(0, String::len)
    }

    fn has_whole_path(&self) -> bool {
        self.path.as_ref().is_some_and(|p| p.starts_with('/'))
    }
}

/// How many were met so far.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Count {
    pub met: u64,
    /// There were others, not counted: @met is the least.
    pub more: bool,
}

impl Count {
    fn any(self) -> bool {
        self.met != 0 || self.more
    }

    /// It with what it is of: @one or @many.
    fn text(self, one: &str, many: &str) -> Option<String> {
        let least = if self.more { "at least " } else { "" };
        let of = if self.met == 1 { one } else { many };
        self.any().then(|| format!("{least}{} {of}", self.met))
    }
}

/// How many of each kind, each file and folder in one of them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Counts {
    pub damaged: Count,
    pub unverified: Count,
    /// Files that could not be read for a reason that is no damage.
    pub unread: Count,
    pub folders: Count,
}

impl Counts {
    pub fn any(&self) -> bool {
        [self.damaged, self.unverified, self.unread, self.folders]
            .into_iter()
            .any(Count::any)
    }

    fn of(&mut self, entry: &Entry) -> &mut Count {
        match (entry.what, entry.doubt()) {
            (What::Folder, _) => &mut self.folders,
            (What::File, DoubtKind::Damaged) => &mut self.damaged,
            (What::File, DoubtKind::Unverified) => &mut self.unverified,
            (What::File, DoubtKind::Unread) => &mut self.unread,
        }
    }

    /// A line for the screen; None if nothing was met, which says nothing of the disk.
    pub fn line(&self) -> Option<String> {
        let parts: Vec<String> = [
            self.damaged.text("file damaged", "files damaged"),
            self.unverified
                .text("file cannot be verified", "files cannot be verified"),
            self.unread
                .text("file not completely read", "files not completely read"),
            self.folders
                .text("folder may miss entries", "folders may miss entries"),
        ]
        .into_iter()
        .flatten()
        .collect();
        (!parts.is_empty()).then(|| format!("So far: {}.", parts.join(", ")))
    }
}

/// What a disk's list says, beside the disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Listed {
    /// Names the list in this process, for [`crate::api::losses`].
    pub list: u64,
    pub counts: Counts,
    /// The damage known of the same disk when it was closed before.
    pub earlier: Option<DiskState>,
}

/// A copy of a list.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Losses {
    pub counts: Counts,
    /// What was lost, then what was skipped, the worst first, then as it was met. Fewer than the counts
    /// say if one has [`Count::more`].
    pub entries: Vec<Entry>,
}

/// The list of one disk as one writer left it: a disk written since has another @seq, so another list.
struct List {
    id: u64,
    uuid: [u8; 16],
    seq: u64,
    /// As it was when it was closed last; None while it is open.
    closed: Option<Disk>,
    earlier: Option<DiskState>,
    /// Each with its number in the order they were met.
    entries: HashMap<SubvolInum, (u64, Entry)>,
    counts: Counts,
    path_bytes: usize,
}

impl List {
    /// Whether @more fits beside @used in @max, of which only what is @serious gets the last @reserved.
    fn fits(used: usize, more: usize, max: usize, reserved: usize, serious: bool) -> bool {
        used + more <= if serious { max } else { max - reserved }
    }

    /// @found noted: once for each file and folder, by the worst that was met.
    fn add(&mut self, mut found: Entry) {
        let old = self.entries.get(&found.inum);
        if old.is_none()
            && !Self::fits(
                self.entries.len(),
                1,
                ENTRIES_MAX,
                ENTRIES_RESERVED,
                found.serious(),
            )
        {
            self.counts.of(&found).more = true;
            return;
        }
        let mut met = self.entries.len() as u64;
        if let Some((nr, old)) = old {
            met = *nr;
            self.counts.of(old).met -= 1;
            self.path_bytes -= old.path_len();
            if old.has_whole_path() || found.path.is_none() {
                found.path.clone_from(&old.path);
            }
            if old.doubt() >= found.doubt() {
                (found.kind, found.cause) = (old.kind, old.cause);
            }
        }
        let bytes = found.path_len();
        if !Self::fits(
            self.path_bytes,
            bytes,
            PATHS_MAX,
            PATHS_RESERVED,
            found.serious(),
        ) {
            found.path = None;
        }
        self.path_bytes += found.path_len();
        self.counts.of(&found).met += 1;
        self.entries.insert(found.inum, (met, found));
    }

    fn listed(&self) -> Listed {
        Listed {
            list: self.id,
            counts: self.counts,
            earlier: self.earlier,
        }
    }

    fn copy(&self) -> Losses {
        let mut entries: Vec<&(u64, Entry)> = self.entries.values().collect();
        entries.sort_unstable_by_key(|(met, e)| (e.what, Reverse(e.doubt()), *met));
        Losses {
            counts: self.counts,
            entries: entries.into_iter().map(|(_, e)| e.clone()).collect(),
        }
    }
}

/// The list of every disk opened since the process began, as far as [`CLOSED_MAX`] allows.
#[derive(Default)]
pub(crate) struct Lists {
    /// Those closed in the order they were closed.
    lists: Vec<List>,
    last_id: u64,
}

/// @lists for a moment: never over a call of the engine.
pub(crate) fn locked(lists: &Mutex<Lists>) -> MutexGuard<'_, Lists> {
    lists.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Lists {
    /// The list of the disk @uuid whose superblock was written @seq times, now open: the one it had
    /// before if nobody wrote to it since, else a new one.
    pub(crate) fn begin(&mut self, uuid: [u8; 16], seq: u64) -> u64 {
        let same = |l: &&mut List| (l.uuid, l.seq) == (uuid, seq);
        if let Some(list) = self.lists.iter_mut().find(same) {
            list.closed = None;
            return list.id;
        }
        self.last_id += 1;
        self.lists.push(List {
            id: self.last_id,
            uuid,
            seq,
            closed: None,
            earlier: None,
            entries: HashMap::new(),
            counts: Counts::default(),
            path_bytes: 0,
        });
        self.last_id
    }

    fn get(&self, id: u64) -> Option<&List> {
        self.lists.iter().find(|l| l.id == id)
    }

    /// @found in the list @id, also after its disk was closed. A list no longer kept takes nothing.
    pub(crate) fn add(&mut self, id: u64, found: Entry) {
        if let Some(list) = self.lists.iter_mut().find(|l| l.id == id) {
            list.add(found);
        }
    }

    pub(crate) fn listed(&self, id: u64) -> Option<Listed> {
        self.get(id).map(List::listed)
    }

    pub(crate) fn losses(&self, id: u64) -> Option<Losses> {
        self.get(id).map(List::copy)
    }

    /// The disk of the list @id closed, @disk being the last known of it.
    pub(crate) fn close(&mut self, id: u64, disk: Disk) {
        let Some(at) = self.lists.iter().position(|l| l.id == id) else {
            return;
        };
        let mut list = self.lists.remove(at);
        let damage = Some(disk.state).filter(|s| s.is_damage());
        list.earlier = list.earlier.max(damage);
        list.closed = Some(disk);
        self.lists.push(list);
        self.trim();
    }

    /// The lists of closed disks over [`CLOSED_MAX`] dropped: first one that says nothing, then the
    /// one closed first.
    fn trim(&mut self) {
        let closed = |l: &List| l.closed.is_some();
        while self.lists.iter().filter(|l| closed(l)).count() > CLOSED_MAX {
            let empty = |l: &List| closed(l) && !l.counts.any() && l.earlier.is_none();
            let at = self.lists.iter().position(empty);
            let Some(at) = at.or_else(|| self.lists.iter().position(closed)) else {
                return;
            };
            let dropped = self.lists.remove(at);
            if dropped.counts.any() {
                let root = uuid_text(&dropped.uuid);
                log(
                    Priority::Warn,
                    &format!("{root}: its list of losses is no longer kept"),
                );
            }
        }
    }

    /// The disks that were closed and not opened again, each as it was then, with its list as it is now.
    pub(crate) fn closed(&self) -> Vec<Disk> {
        let closed = self.lists.iter().filter_map(|list| {
            let listed = Some(list.listed());
            list.closed.clone().map(|disk| Disk { listed, ..disk })
        });
        closed.collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::Access;

    fn entry(inum: u64, kind: Kind) -> Entry {
        let e = AppError::new(kind, "failed");
        let path = Some(format!("/f{inum}"));
        Entry::new(What::File, SubvolInum { subvol: 1, inum }, path, &e)
    }

    fn folder(inum: u64, kind: Kind) -> Entry {
        Entry {
            what: What::Folder,
            ..entry(inum, kind)
        }
    }

    fn disk(state: DiskState) -> Disk {
        Disk {
            root_id: "id".into(),
            title: "t".into(),
            device: "d".into(),
            access: Access::Closed,
            state,
            not_removed_safely: false,
            listed: None,
        }
    }

    /// Lists with one of the disk 1, open, and its number.
    fn one() -> (Lists, u64) {
        let mut lists = Lists::default();
        let id = lists.begin([1; 16], 5);
        (lists, id)
    }

    fn met(counts: &Counts) -> [u64; 4] {
        [
            counts.damaged,
            counts.unverified,
            counts.unread,
            counts.folders,
        ]
        .map(|c| c.met)
    }

    #[test]
    fn each_kind_is_counted_apart_and_only_damage_as_damaged() {
        let (mut lists, id) = one();
        assert_eq!(lists.listed(id).unwrap().counts.line(), None);
        for (inum, kind, counts) in [
            (1, Kind::Unverified, [0, 1, 0, 0]),
            (2, Kind::Damaged, [1, 1, 0, 0]),
            (3, Kind::Gone, [1, 1, 1, 0]),
            (4, Kind::Timeout, [1, 1, 2, 0]),
            (5, Kind::Io, [1, 1, 3, 0]),
            (6, Kind::Unread, [1, 1, 4, 0]),
            (7, Kind::Refused, [1, 1, 5, 0]),
            (8, Kind::Internal, [1, 1, 6, 0]),
        ] {
            lists.add(id, entry(inum, kind));
            let is = lists.listed(id).unwrap().counts;
            assert_eq!(met(&is), counts, "{kind:?}");
        }
        lists.add(id, folder(9, Kind::Damaged));
        let losses = lists.losses(id).unwrap();
        assert_eq!(met(&losses.counts), [1, 1, 6, 1], "a folder is no file");
        assert_eq!(
            losses.counts.line().unwrap(),
            "So far: 1 file damaged, 1 file cannot be verified, 6 files not completely read, \
             1 folder may miss entries."
        );
        assert!(losses.entries.iter().all(|e| e.missing.is_none()));
    }

    #[test]
    fn what_was_lost_comes_first_then_the_worst() {
        let (mut lists, id) = one();
        for e in [
            entry(1, Kind::Io),
            entry(2, Kind::Unverified),
            entry(3, Kind::Damaged),
            folder(4, Kind::Unread),
            entry(5, Kind::Damaged),
            folder(6, Kind::Damaged),
        ] {
            lists.add(id, e);
        }
        let entries = lists.losses(id).unwrap().entries;
        let order: Vec<u64> = entries.iter().map(|e| e.inum.inum).collect();
        assert_eq!(order, [6, 4, 3, 5, 2, 1]);
    }

    #[test]
    fn a_file_met_again_is_one_entry_and_the_worse_stays() {
        let (mut lists, id) = one();
        for (kind, stays, counts) in [
            (Kind::Timeout, Kind::Timeout, [0, 0, 1, 0]),
            (Kind::Io, Kind::Timeout, [0, 0, 1, 0]),
            (Kind::Unverified, Kind::Unverified, [0, 1, 0, 0]),
            (Kind::Damaged, Kind::Damaged, [1, 0, 0, 0]),
            (Kind::Unverified, Kind::Damaged, [1, 0, 0, 0]),
            (Kind::Gone, Kind::Damaged, [1, 0, 0, 0]),
        ] {
            lists.add(id, entry(1, kind));
            let losses = lists.losses(id).unwrap();
            assert_eq!(losses.entries.len(), 1, "{kind:?}");
            assert_eq!(losses.entries[0].kind, stays, "{kind:?}");
            assert_eq!(met(&losses.counts), counts, "{kind:?}");
        }
        assert_eq!(
            lists.losses(id).unwrap().entries[0].cause,
            Cause::Damaged,
            "the cause goes with the kind"
        );
    }

    #[test]
    fn the_first_whole_path_stays() {
        let (mut lists, id) = one();
        for (path, stays) in [
            (None, None),
            (Some("a/f"), Some("a/f")),
            (None, Some("a/f")),
            (Some("/x/a/f"), Some("/x/a/f")),
            (Some("/other"), Some("/x/a/f")),
        ] {
            let path = path.map(String::from);
            lists.add(
                id,
                Entry {
                    path,
                    ..entry(1, Kind::Damaged)
                },
            );
            let is = lists.losses(id).unwrap().entries.remove(0).path;
            assert_eq!(is.as_deref(), stays);
        }
        let list = lists.get(id).unwrap();
        assert_eq!(list.path_bytes, "/x/a/f".len());
    }

    #[test]
    fn beyond_the_bound_the_counts_say_at_least_and_damage_still_has_room() {
        let (mut lists, id) = one();
        let common = (ENTRIES_MAX - ENTRIES_RESERVED) as u64;
        for inum in 0..common {
            lists.add(id, entry(inum, Kind::Unverified));
        }
        let counts = |lists: &Lists| lists.listed(id).unwrap().counts;
        assert!(!counts(&lists).unverified.more, "all counted");
        lists.add(id, entry(common, Kind::Unverified));
        let is = counts(&lists);
        assert_eq!((is.unverified.met, is.unverified.more), (common, true));
        assert_eq!(
            is.line().unwrap(),
            format!("So far: at least {common} files cannot be verified.")
        );
        // One that is in it already is still told when it turns out worse.
        lists.add(id, entry(0, Kind::Damaged));
        for inum in 0..ENTRIES_RESERVED as u64 {
            lists.add(id, entry(common + 1 + inum, Kind::Damaged));
        }
        let is = counts(&lists);
        assert_eq!(is.damaged.met, 1 + ENTRIES_RESERVED as u64);
        assert!(!is.damaged.more);
        assert_eq!(is.unverified.met, common - 1);
        lists.add(id, entry(u64::MAX, Kind::Damaged));
        assert!(counts(&lists).damaged.more);
        assert_eq!(lists.losses(id).unwrap().entries.len(), ENTRIES_MAX);
    }

    #[test]
    fn beyond_the_room_for_paths_an_entry_is_counted_without_one() {
        let (mut lists, id) = one();
        let long = |inum, kind| Entry {
            path: Some("/".repeat(1 << 20)),
            ..entry(inum, kind)
        };
        for inum in 0..4 {
            lists.add(id, long(inum, Kind::Unverified));
        }
        lists.add(id, long(4, Kind::Damaged));
        lists.add(id, long(5, Kind::Damaged));
        let losses = lists.losses(id).unwrap();
        assert_eq!(met(&losses.counts), [2, 4, 0, 0]);
        let named = |inum| {
            let e = losses.entries.iter().find(|e| e.inum.inum == inum);
            e.unwrap().path.is_some()
        };
        assert_eq!(
            [0, 1, 2, 3, 4, 5].map(named),
            [true, true, true, false, true, false]
        );
    }

    #[test]
    fn the_same_disk_again_goes_on_with_its_list_unless_it_was_written() {
        let (mut lists, id) = one();
        lists.add(id, entry(1, Kind::Damaged));
        lists.close(id, disk(DiskState::DamageFound));
        assert_eq!(lists.begin([1; 16], 5), id);
        assert!(lists.closed().is_empty(), "open again");
        let listed = lists.listed(id).unwrap();
        assert_eq!(listed.counts.damaged.met, 1);
        assert_eq!(listed.earlier, Some(DiskState::DamageFound));
        // The damage stays known when it was not met again.
        lists.close(id, disk(DiskState::Unread));
        let earlier = lists.listed(id).unwrap().earlier;
        assert_eq!(earlier, Some(DiskState::DamageFound));

        for other in [lists.begin([1; 16], 6), lists.begin([2; 16], 5)] {
            assert_ne!(other, id);
            let listed = lists.listed(other).unwrap();
            assert_eq!((listed.counts.any(), listed.earlier), (false, None));
        }
        assert_eq!(lists.losses(id).unwrap().entries.len(), 1, "still there");
    }

    #[test]
    fn damage_seen_only_at_the_close_stays_and_a_late_failure_is_added() {
        let (mut lists, id) = one();
        lists.close(id, disk(DiskState::DamageFound));
        let closed = lists.closed().remove(0);
        assert_eq!(closed.state, DiskState::DamageFound);
        assert_eq!(closed.listed.unwrap().list, id);
        lists.add(id, entry(1, Kind::Gone));
        let counts = lists.closed().remove(0).listed.unwrap().counts;
        assert_eq!(met(&counts), [0, 0, 1, 0]);
    }

    #[test]
    fn of_the_closed_disks_the_empty_lists_go_first() {
        let mut lists = Lists::default();
        let ids: Vec<u64> = (0..=CLOSED_MAX as u8)
            .map(|n| lists.begin([n; 16], 1))
            .collect();
        for (n, id) in ids.iter().enumerate() {
            if n != 2 {
                lists.add(*id, entry(1, Kind::Damaged));
            }
            lists.close(*id, disk(DiskState::NoDamageRecorded));
        }
        assert_eq!(lists.closed().len(), CLOSED_MAX);
        assert_eq!(lists.losses(ids[2]), None, "it said nothing");
        let next = lists.begin([99; 16], 1);
        lists.add(next, entry(1, Kind::Damaged));
        lists.close(next, disk(DiskState::NoDamageRecorded));
        assert_eq!(lists.losses(ids[0]), None, "closed first");
        lists.add(ids[0], entry(2, Kind::Damaged));
        assert!(lists.losses(ids[1]).is_some() && lists.losses(next).is_some());
    }
}
