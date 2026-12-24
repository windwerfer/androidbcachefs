// SPDX-License-Identifier: GPL-2.0-only
//! What the app says of each disk (plan-goal6 4.1): what the disk says of itself, what the reads met,
//! and the text of both. Never that a disk is sound: the app does not check it whole. A [`Snapshot`]
//! is a copy that the screen takes without waiting for the engine.

use abfs_fs_read::{Damage, Origin, State as Known};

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

    fn text(self) -> &'static str {
        match self {
            DiskState::NoDamageRecorded => {
                "No damage recorded. The app does not check the whole disk."
            }
            DiskState::CheckDue => "A check is due. Run a check on a Linux computer.",
            DiskState::Unread => {
                "Something could not be read: the cable, the connection or a bad place on the disk."
            }
            DiskState::DamageRecorded => {
                "Damage recorded on the disk. Copy your files before it is used or repaired on a \
                 Linux computer."
            }
            DiskState::DamageFound => {
                "Damage found while reading. Copy your files before the disk is used or repaired on \
                 a Linux computer."
            }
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
    /// Its superblock was read, and why the open failed.
    CannotOpen(String),
}

/// A disk with a bcachefs filesystem.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Disk {
    pub root_id: String,
    pub title: String,
    pub device: String,
    pub access: Access,
    pub state: DiskState,
    /// A note, beside any state: it was not shut down when it was last written.
    pub not_removed_safely: bool,
}

impl Disk {
    /// Its lines on the screen. Of a disk that cannot be reached that no damage is known, or that
    /// reads failed, says nothing more.
    fn lines(&self) -> Vec<String> {
        let (access, reached) = match &self.access {
            Access::Open => ("open, read-only".to_string(), true),
            Access::Locked => (crate::registry::LOCKED.to_string(), true),
            Access::Gone(why) => (format!("gone: {why}"), false),
            Access::CannotOpen(why) => (format!("cannot be opened: {why}"), false),
        };
        let mut lines = vec![format!(
            "{} ({}) on {}: {access}",
            self.title, self.root_id, self.device
        )];
        if reached || !matches!(self.state, DiskState::NoDamageRecorded | DiskState::Unread) {
            lines.push(self.state.text().to_string());
        }
        if self.not_removed_safely && !matches!(self.access, Access::Gone(_)) {
            lines.push("This stick was not removed safely.".to_string());
        }
        lines
    }
}

/// The failure of the last open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// Of a disk whose superblock was read: [`Access::CannotOpen`].
    Disk(Disk),
    /// Any other: no such device, no bcachefs, open already.
    Other(String),
}

/// What the app knows, as of the last call that ended.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Snapshot {
    /// The devices being opened.
    pub opening: Vec<String>,
    /// The open volumes, and those gone and not closed yet.
    pub disks: Vec<Disk>,
    /// None once an open succeeds.
    pub failure: Option<Failure>,
    /// Why no call runs any more, until the app starts again.
    pub stopped: Option<String>,
}

impl Snapshot {
    /// The text for the app's screen.
    pub fn text(&self) -> String {
        let mut lines: Vec<String> = self.stopped.iter().cloned().collect();
        lines.extend(
            self.opening
                .iter()
                .map(|device| format!("Opening {device} ...")),
        );
        lines.extend(self.disks.iter().flat_map(Disk::lines));
        if lines.is_empty() {
            lines
                .push("No bcachefs disk is open. Plug in a USB disk and allow access.".to_string());
        }
        match &self.failure {
            Some(Failure::Disk(disk)) => lines.extend(disk.lines()),
            Some(Failure::Other(e)) => lines.push(format!("Last failure: {e}")),
            None => {}
        }
        lines.join("\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
            access,
            state,
            not_removed_safely,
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

    #[test]
    fn a_disks_lines_are_its_access_its_state_and_the_note() {
        let unsafely = "This stick was not removed safely.";
        for state in STATES {
            for access in [Access::Open, Access::Locked] {
                let lines = disk(access.clone(), state, false).lines();
                assert_eq!(lines[1..], [state.text()], "{access:?}");
                let lines = disk(access, state, true).lines();
                assert_eq!(lines[1..], [state.text(), unsafely]);
            }
            // Gone or refused: only what is more than that.
            let more = !matches!(state, DiskState::NoDamageRecorded | DiskState::Unread);
            let want: Vec<&str> = more.then_some(state.text()).into_iter().collect();
            let gone = disk(Access::Gone("why".into()), state, true).lines();
            assert_eq!(gone[0], "t (id) on d: gone: why");
            assert_eq!(gone[1..], want);
            let refused = disk(Access::CannotOpen("why".into()), state, false).lines();
            assert_eq!(refused[0], "t (id) on d: cannot be opened: why");
            assert_eq!(refused[1..], want);
        }
    }

    #[test]
    fn the_text_has_every_part() {
        let mut snapshot = Snapshot::default();
        let none = "No bcachefs disk is open. Plug in a USB disk and allow access.";
        assert_eq!(snapshot.text(), none);
        snapshot.failure = Some(Failure::Other("Io: e".into()));
        assert_eq!(snapshot.text(), format!("{none}\nLast failure: Io: e"));
        snapshot.opening.push("usb:1".into());
        assert_eq!(snapshot.text(), "Opening usb:1 ...\nLast failure: Io: e");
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
        assert_eq!(lines[2], "t (id) on d: open, read-only");
        assert_eq!(lines[4], "t (id) on d: cannot be opened: why");
    }
}
