// SPDX-License-Identifier: GPL-2.0-only
//! What the app says of each disk (plan-goal6 4.1): what the disk says of itself, what the reads met,
//! and the text of both. Never that a disk is sound: the app does not check it whole. A [`Snapshot`]
//! is a copy that the screen takes without waiting for the engine.

use abfs_fs_read::{Damage, Origin, State as Known};
use abfs_ui::texts;

use crate::error::{AppError, Kind};
use crate::losses::Listed;
use crate::rescue::Offer;
use crate::settings::Settings;

/// What is known of a disk's damage. The later one wins if several are true.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum DiskState {
    /// None of the others.
    NoDamageRecorded,
    /// The disk asks for a check; also after some version changes, so not damage.
    CheckDue,
    /// A read of the device failed: a cable, an unplugged disk or a bad place on it. Never damage.
    Unread,
    /// The disk said so before it was opened.
    DamageRecorded,
    /// Met since it was opened.
    DamageFound,
}

impl DiskState {
    pub fn of(damage: &Damage, check_due: bool) -> DiskState {
        DiskState::from(damage.state(), damage.has(Origin::Found), check_due)
    }

    fn from(known: Known, found: bool, check_due: bool) -> DiskState {
        match known {
            Known::Damaged if found => DiskState::DamageFound,
            Known::Damaged => DiskState::DamageRecorded,
            Known::Unread => DiskState::Unread,
            Known::NothingMet if check_due => DiskState::CheckDue,
            Known::NothingMet => DiskState::NoDamageRecorded,
        }
    }

    pub fn is_damage(self) -> bool {
        self >= DiskState::DamageRecorded
    }

    /// The same without what is no news of damage, and whether it was recorded or found.
    pub(crate) fn met(self) -> Known {
        match self {
            DiskState::NoDamageRecorded | DiskState::CheckDue => Known::NothingMet,
            DiskState::Unread => Known::Unread,
            DiskState::DamageRecorded | DiskState::DamageFound => Known::Damaged,
        }
    }

    fn text(self) -> &'static str {
        match self {
            DiskState::NoDamageRecorded => texts::NO_DAMAGE_RECORDED,
            DiskState::CheckDue => texts::CHECK_DUE,
            DiskState::Unread => texts::UNREAD,
            DiskState::DamageRecorded => texts::DAMAGE_RECORDED,
            DiskState::DamageFound => texts::DAMAGE_FOUND,
        }
    }
}

/// Whether the disk's files can be reached.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Access {
    Open,
    /// Encrypted, and no key: its state is what its superblock says.
    Locked,
    /// Why it is gone.
    Gone(String),
    /// The app closed it.
    Closed,
    /// The app closed it, and the disk was seen since as somebody left it who wrote to it: what is said
    /// here is of an earlier state of it.
    Superseded,
    /// Its superblock was read, and why the open failed.
    CannotOpen(String),
}

/// A disk with a bcachefs filesystem.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Disk {
    pub root_id: String,
    pub title: String,
    pub device: String,
    /// The bytes of the whole device.
    pub size: u64,
    pub access: Access,
    pub state: DiskState,
    /// A note, beside any state: it was not shut down when it was last written.
    pub not_removed_safely: bool,
    /// What its list says; None of a disk that was never open.
    pub listed: Option<Listed>,
}

impl Disk {
    /// Its state, or the damage known of it when it was open before.
    pub fn known(&self) -> DiskState {
        let earlier = self.listed.and_then(|l| l.earlier);
        earlier.map_or(self.state, |earlier| self.state.max(earlier))
    }

    /// Whether something was met that is still to be told once it is closed.
    fn has_losses(&self) -> bool {
        self.known().is_damage() || self.listed.is_some_and(|l| l.counts.any())
    }

    /// Whether it is there and held open by the app, also if its files need a key.
    pub(crate) fn is_reached(&self) -> bool {
        matches!(self.access, Access::Open | Access::Locked)
    }

    /// @stopped: the engine makes no call any more ([`Snapshot::stopped`]).
    pub(crate) fn access_text(&self, stopped: bool) -> String {
        match &self.access {
            Access::Open if stopped => texts::STOPPED.to_string(),
            Access::Open => texts::OPEN.to_string(),
            Access::Locked => texts::LOCKED.to_string(),
            Access::Gone(why) => texts::gone(why),
            Access::Closed => texts::CLOSED.to_string(),
            Access::Superseded => texts::SUPERSEDED.to_string(),
            Access::CannotOpen(why) => texts::cannot_be_opened(why),
        }
    }

    /// What is said of its state. Of a disk that cannot be reached that no damage is known, or that
    /// reads failed, says nothing more. Of one that does not open no file can be copied.
    pub(crate) fn state_text(&self) -> Option<String> {
        let state = self.known();
        let reached = self.is_reached();
        if self.access == Access::Superseded {
            state.is_damage().then(|| texts::DAMAGE_THEN.to_string())
        } else if state.is_damage() && !matches!(self.access, Access::CannotOpen(_)) {
            Some(texts::copy_first(state.text()))
        } else {
            let more = !matches!(state, DiskState::NoDamageRecorded | DiskState::Unread);
            (reached || more).then(|| state.text().to_string())
        }
    }

    /// The note on how it was removed, of a disk that is there.
    pub(crate) fn note(&self) -> Option<&'static str> {
        let past = matches!(
            self.access,
            Access::Gone(_) | Access::Closed | Access::Superseded
        );
        (self.not_removed_safely && !past).then_some(texts::NOT_REMOVED_SAFELY)
    }

    /// Its lines in a text.
    fn lines(&self, stopped: bool) -> Vec<String> {
        let mut lines = vec![format!(
            "{} ({}) on {}: {}",
            self.title,
            self.root_id,
            self.device,
            self.access_text(stopped)
        )];
        lines.extend(self.state_text());
        lines.extend(self.listed.and_then(|l| l.counts.line()));
        lines.extend(self.note().map(String::from));
        lines
    }
}

/// The failure of the last open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// Of a disk whose superblock was read: [`Access::CannotOpen`].
    Disk(Disk),
    /// Any other: no such device, no bcachefs, open already.
    Other { why: String, device: String },
}

impl Failure {
    /// @error of the open of @device, which stands by itself, not also before the reason.
    pub(crate) fn other(error: &str, device: &str) -> Failure {
        let why = error.strip_prefix(device);
        let why = why.and_then(|rest| rest.strip_prefix(": "));
        Failure::Other {
            why: why.unwrap_or(error).to_string(),
            device: device.to_string(),
        }
    }
}

/// How many opens and reads were refused since the process began for what is wrong with a file, as far as there
/// is a warning about it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Refusals {
    /// Of files that the option "Open unverified files too" opens ([`AppError::liftable`]).
    pub unverified: u64,
    /// Of files that it does not open either ([`AppError::unchecked`]).
    pub unchecked: u64,
    /// Of files that are damaged or could not be read ([`AppError::rescuable`]).
    pub damaged: u64,
    /// The [`AppError::place`] of the last one of @unchecked.
    pub unchecked_on: Option<u64>,
    /// That of the last one of @damaged.
    pub damaged_on: Option<u64>,
}

impl Refusals {
    pub const NONE: Refusals = Refusals {
        unverified: 0,
        unchecked: 0,
        damaged: 0,
        unchecked_on: None,
        damaged_on: None,
    };

    /// @e counted, if it is such a refusal; whether it is.
    pub fn count(&mut self, e: &AppError) -> bool {
        match e.kind {
            Kind::Unverified if e.unchecked => {
                self.unchecked += 1;
                self.unchecked_on = e.place;
            }
            Kind::Unverified if e.liftable => self.unverified += 1,
            _ if e.rescuable() => {
                self.damaged += 1;
                self.damaged_on = e.place;
            }
            _ => return false,
        }
        true
    }
}

/// What the app knows, as of the last call that ended.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Snapshot {
    /// The devices being opened.
    pub opening: Vec<String>,
    /// The open volumes, and those gone and not closed yet.
    pub disks: Vec<Disk>,
    /// Those closed since the process began and not opened again, as they were then.
    pub closed: Vec<Disk>,
    /// None once an open succeeds.
    pub failure: Option<Failure>,
    /// Why no call runs any more, until the app starts again.
    pub stopped: Option<String>,
    /// In the text, but not in the report.
    pub refused: Refusals,
    /// Not in the text, as what follows.
    pub settings: Settings,
    /// Whether the last change of the settings could not be saved.
    pub unsaved: bool,
    /// Of the open disks those that can have the rescue place, and whether it is on.
    pub rescues: Vec<Offer>,
}

impl Snapshot {
    /// The text for the app's screen. A refused file is in it too: where no screen can be drawn there is no
    /// warning, and the notification leads here.
    pub fn text(&self) -> String {
        let mut lines = self.lines();
        if self.refused.unverified + self.refused.unchecked > 0 {
            lines.push(texts::REFUSED.into());
        }
        if self.refused.damaged > 0 {
            lines.push(texts::REFUSED_NOT_WHOLE.into());
        }
        lines.join("\n")
    }

    /// Whether no disk is connected or being opened, and one could be.
    pub(crate) fn is_idle(&self) -> bool {
        self.stopped.is_none() && self.opening.is_empty() && self.disks.is_empty()
    }

    /// The disks of which something is to be told though they are not open: those closed, then the
    /// one that could not be opened.
    pub(crate) fn others(&self) -> Vec<Disk> {
        // The disk that could not be opened again is not also one that was closed: once, with its list.
        let failed = match &self.failure {
            Some(Failure::Disk(disk)) => disk.listed.map(|l| l.list),
            _ => None,
        };
        let is_failed = |disk: &&Disk| failed.is_some() && disk.listed.map(|l| l.list) == failed;
        let closed = self.closed.iter().filter(|disk| disk.has_losses());
        let mut others: Vec<Disk> = closed.filter(|d| !is_failed(d)).cloned().collect();
        if let Some(Failure::Disk(disk)) = &self.failure {
            // The list may have grown since.
            let now = self.closed.iter().find(is_failed);
            let listed = now.map_or(disk.listed, |disk| disk.listed);
            others.push(Disk {
                listed,
                ..disk.clone()
            });
        }
        others
    }

    /// Why the last open failed, if that was no disk with bcachefs, and of which device.
    pub(crate) fn other_failure(&self) -> Option<(&str, &str)> {
        match &self.failure {
            Some(Failure::Other { why, device }) => Some((why, device)),
            Some(Failure::Disk(_)) | None => None,
        }
    }

    pub(crate) fn lines(&self) -> Vec<String> {
        let stopped = self.stopped.is_some();
        let mut lines: Vec<String> = self.stopped.iter().cloned().collect();
        lines.extend(self.opening.iter().map(|device| texts::opening(device)));
        lines.extend(self.disks.iter().flat_map(|d| d.lines(stopped)));
        if self.is_idle() {
            lines.push(texts::NO_DISK.to_string());
        }
        lines.extend(self.others().iter().flat_map(|d| d.lines(stopped)));
        let failure = self.other_failure();
        lines.extend(failure.map(|(why, on)| format!("{}: {why} ({on})", texts::LAST_FAILURE)));
        lines
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::losses::{Count, Counts};

    #[test]
    fn the_option_is_not_in_the_text() {
        let on = Snapshot {
            settings: Settings {
                unverified_too: true,
                ..Settings::default()
            },
            ..Snapshot::default()
        };
        assert_eq!(
            on.text(),
            Snapshot::default().text(),
            "no place on a screen"
        );
    }

    #[test]
    fn refused_files_are_in_the_text_as_a_screen_may_be_missing() {
        let text = |unverified, unchecked, damaged| {
            let mut snapshot = Snapshot::default();
            snapshot.refused.unverified = unverified;
            snapshot.refused.unchecked = unchecked;
            snapshot.refused.damaged = damaged;
            assert_eq!(snapshot.lines(), [texts::NO_DISK], "not in the report");
            snapshot.text()
        };
        let with = |lines: &[&str]| {
            let mut all = vec![texts::NO_DISK];
            all.extend(lines);
            all.join("\n")
        };
        assert_eq!(text(0, 0, 0), with(&[]));
        assert_eq!(text(2, 0, 0), with(&[texts::REFUSED]));
        assert_eq!(text(0, 1, 0), with(&[texts::REFUSED]));
        assert_eq!(text(0, 0, 3), with(&[texts::REFUSED_NOT_WHOLE]));
        assert_eq!(
            text(1, 1, 1),
            with(&[texts::REFUSED, texts::REFUSED_NOT_WHOLE])
        );
    }

    #[test]
    fn known_damage_wins_then_a_failed_read_then_a_check_that_is_due() {
        use DiskState as S;
        for (known, found, check_due, state) in [
            (Known::NothingMet, false, false, S::NoDamageRecorded),
            (Known::NothingMet, false, true, S::CheckDue),
            (Known::Unread, false, false, S::Unread),
            (Known::Unread, false, true, S::Unread),
            (Known::Damaged, false, false, S::DamageRecorded),
            (Known::Damaged, false, true, S::DamageRecorded),
            (Known::Damaged, true, false, S::DamageFound),
            (Known::Damaged, true, true, S::DamageFound),
        ] {
            let is = DiskState::from(known, found, check_due);
            assert_eq!(is, state, "{known:?}, found {found}, due {check_due}");
            let damage = matches!(known, Known::Damaged);
            assert_eq!(is.is_damage(), damage, "{is:?}");
            assert_eq!(is.met(), known, "{is:?}");
        }
    }

    const STATES: [DiskState; 5] = [
        DiskState::NoDamageRecorded,
        DiskState::CheckDue,
        DiskState::Unread,
        DiskState::DamageRecorded,
        DiskState::DamageFound,
    ];

    fn disk(access: Access, state: DiskState, not_removed_safely: bool) -> Disk {
        Disk {
            root_id: "id".into(),
            title: "t".into(),
            device: "d".into(),
            size: 0,
            access,
            state,
            not_removed_safely,
            listed: None,
        }
    }

    #[test]
    fn no_state_promises_a_sound_disk_and_only_damage_is_called_that() {
        for (i, state) in STATES.into_iter().enumerate() {
            let text = state.text();
            let lower = text.to_lowercase();
            assert!(
                !lower.contains("clean") && !lower.contains("health"),
                "{text}"
            );
            let says = lower.starts_with("damage ");
            assert_eq!(says, state.is_damage(), "{text}");
            assert!(STATES[..i].iter().all(|s| s.text() != text), "{text}");
        }
    }

    /// What is said of a disk in @state that may still be copied.
    fn said(state: DiskState) -> String {
        const ADVICE: &str = "Copy your files to another disk before you try to repair this one.";
        if state.is_damage() {
            format!("{} {ADVICE}", state.text())
        } else {
            state.text().to_string()
        }
    }

    #[test]
    fn a_disks_lines_are_its_access_its_state_and_the_note() {
        let unsafely = "This stick was not removed safely.";
        for state in STATES {
            for access in [Access::Open, Access::Locked] {
                let lines = disk(access.clone(), state, false).lines(false);
                assert_eq!(lines[1..], [said(state)], "{access:?}");
                let lines = disk(access, state, true).lines(false);
                assert_eq!(lines[1..], [said(state), unsafely.to_string()]);
            }
            // Gone or refused: only what is more than that.
            let more = !matches!(state, DiskState::NoDamageRecorded | DiskState::Unread);
            let want: Vec<String> = more.then(|| said(state)).into_iter().collect();
            let gone = disk(Access::Gone("why".into()), state, true).lines(false);
            assert_eq!(gone[0], "t (id) on d: gone: why");
            assert_eq!(gone[1..], want);
            let refused = disk(Access::CannotOpen("why".into()), state, false).lines(false);
            assert_eq!(refused[0], "t (id) on d: cannot be opened: why");
            // None of its files can be copied.
            let want: Vec<&str> = more.then_some(state.text()).into_iter().collect();
            assert_eq!(refused[1..], want);
        }
    }

    fn listed(damaged: u64, unverified: u64, earlier: Option<DiskState>) -> Option<Listed> {
        let count = |met| Count { met, more: false };
        let counts = Counts {
            damaged: count(damaged),
            unverified: count(unverified),
            ..Counts::default()
        };
        Some(Listed {
            list: 1,
            counts,
            changed: 0,
            earlier,
        })
    }

    #[test]
    fn a_disk_with_a_list_has_both_counts_on_one_line() {
        let mut is = disk(Access::Open, DiskState::DamageFound, false);
        is.listed = listed(2, 30_000, None);
        let counts = "So far: 2 files damaged, 30000 files cannot be verified.";
        assert_eq!(
            is.lines(false)[1..],
            [said(DiskState::DamageFound), counts.to_string()]
        );
        is.listed = listed(0, 0, None);
        assert_eq!(is.lines(false).len(), 2, "an empty list says nothing");
    }

    #[test]
    fn damage_met_before_a_replug_is_still_said() {
        let mut is = disk(Access::Open, DiskState::NoDamageRecorded, false);
        is.listed = listed(1, 0, Some(DiskState::DamageFound));
        assert_eq!(is.known(), DiskState::DamageFound);
        assert_eq!(
            is.lines(false)[1..],
            [
                said(DiskState::DamageFound),
                "So far: 1 file damaged.".to_string()
            ]
        );
    }

    #[test]
    fn a_closed_disk_is_shown_only_if_something_was_met() {
        let closed = |state, listed| Disk {
            listed,
            ..disk(Access::Closed, state, true)
        };
        let none = "No bcachefs disk is open. Plug in a USB disk and allow access.";
        let text = |disk| {
            let snapshot = Snapshot {
                closed: vec![disk],
                ..Snapshot::default()
            };
            snapshot.text()
        };
        for state in [DiskState::NoDamageRecorded, DiskState::Unread] {
            assert_eq!(text(closed(state, listed(0, 0, None))), none);
        }
        assert_eq!(
            text(closed(DiskState::Unread, listed(0, 3, None))),
            format!("{none}\nt (id) on d: closed\nSo far: 3 files cannot be verified.")
        );
        assert_eq!(
            text(closed(DiskState::DamageFound, listed(0, 0, None))),
            format!(
                "{none}\nt (id) on d: closed\n{}",
                said(DiskState::DamageFound)
            )
        );
    }

    #[test]
    fn an_earlier_state_is_told_as_one() {
        for (state, then) in STATES.into_iter().map(|s| (s, s.is_damage())) {
            let mut was = disk(Access::Superseded, state, true);
            was.listed = listed(1, 0, None);
            let mut want = vec![format!("t (id) on d: {}", texts::SUPERSEDED)];
            want.extend(then.then(|| texts::DAMAGE_THEN.to_string()));
            want.push("So far: 1 file damaged.".into());
            assert_eq!(was.lines(false), want, "{state:?}");
        }
    }

    #[test]
    fn a_disk_that_does_not_open_again_is_told_once() {
        let mut closed = disk(Access::Closed, DiskState::DamageFound, false);
        closed.listed = listed(2, 0, Some(DiskState::DamageFound));
        let refused = Access::CannotOpen("why".into());
        let mut failed = disk(refused, DiskState::NoDamageRecorded, false);
        // As it was when the open failed: one more was met since.
        failed.listed = listed(1, 0, Some(DiskState::DamageFound));
        let text = |failed: &Disk| {
            let snapshot = Snapshot {
                closed: vec![closed.clone()],
                failure: Some(Failure::Disk(failed.clone())),
                ..Snapshot::default()
            };
            let text = snapshot.text();
            text.lines().skip(1).map(String::from).collect::<Vec<_>>()
        };
        let found = DiskState::DamageFound.text();
        let refused = "t (id) on d: cannot be opened: why";
        let counted = "So far: 2 files damaged.";
        assert_eq!(text(&failed), [refused, found, counted]);
        // Another disk, with a list of its own or none.
        failed.listed = None;
        let closed = "t (id) on d: closed";
        let advised = said(DiskState::DamageFound);
        assert_eq!(text(&failed), [closed, &advised, counted, refused]);
    }

    #[test]
    fn the_text_has_every_part() {
        let mut snapshot = Snapshot::default();
        let none = "No bcachefs disk is open. Plug in a USB disk and allow access.";
        assert_eq!(snapshot.text(), none);
        snapshot.failure = Some(Failure::other("usb:1: e", "usb:1"));
        assert_eq!(snapshot.text(), format!("{none}\nLast failure: e (usb:1)"));
        snapshot.opening.push("usb:1".into());
        assert_eq!(
            snapshot.text(),
            "Opening usb:1 ...\nLast failure: e (usb:1)"
        );
        snapshot.failure = Some(Failure::Disk(disk(
            Access::CannotOpen("why".into()),
            DiskState::DamageRecorded,
            false,
        )));
        snapshot
            .disks
            .push(disk(Access::Open, DiskState::NoDamageRecorded, false));
        snapshot.stopped = Some("restart the app".into());
        let text = snapshot.text();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 6, "{text}");
        assert_eq!(lines[0], "restart the app");
        assert_eq!(
            lines[2],
            "t (id) on d: cannot be read until the app starts again"
        );
        assert_eq!(lines[4], "t (id) on d: cannot be opened: why");
    }
}
