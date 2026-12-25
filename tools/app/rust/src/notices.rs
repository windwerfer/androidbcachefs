// SPDX-License-Identifier: GPL-2.0-only
//! The app's two notifications (docs/agents/plan-damage.md, D9): one as long as a disk is open, which also keeps
//! the app running (`DiskService.java`), and one when a file was refused while other apps are in front, which
//! leads to the warning on the app's screen. Here is which of them is shown, with which words, and when it goes;
//! Java only passes it on. No file is named: a locked device may show them.

use std::time::{Duration, Instant};

use abfs_android_glue::one_line;
use abfs_ui::texts;

use crate::state::{Access, Disk, DiskState, Refusals, Snapshot};

/// The least time between two that are given to Android, which drops what comes too often.
pub const PACE: Duration = Duration::from_secs(1);
/// The least time until the one about a refused file is shown again for another one of the same kind: the user
/// may have swiped it away, and an app may try many files in a row.
const RENEW_AFTER: Duration = Duration::from_secs(10);
/// Android shows no more buttons.
const BUTTONS_MAX: usize = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Id {
    /// The one of the disks that are open.
    Disks,
    /// The one of a refused file.
    Refused,
}

/// What a notification says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    pub title: String,
    pub text: String,
    /// Each with its name and the root that it opens in the file browser.
    pub buttons: Vec<(String, String)>,
}

/// A notification that is to be shown, in place of the one with the same id if there is one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    pub id: Id,
    /// None: it goes.
    pub note: Option<Note>,
}

impl Notice {
    /// Its id, as Java gets it, then the name of its kind for Android's settings, its title, its text, and for each button its
    /// name and root; the id alone if it goes.
    pub fn to_java(&self) -> Vec<String> {
        let (id, kind) = match self.id {
            Id::Disks => ("disks", texts::NOTICE_DISKS),
            Id::Refused => ("refused", texts::NOTICE_REFUSED),
        };
        let mut all = vec![id.to_string()];
        if let Some(note) = &self.note {
            all.extend([kind.to_string(), note.title.clone(), note.text.clone()]);
            let buttons = note.buttons.iter();
            all.extend(buttons.flat_map(|(name, root)| [name.clone(), root.clone()]));
        }
        all
    }
}

/// The notification of a refused file as it was given last.
#[derive(Debug)]
struct Given {
    note: Note,
    /// How many were refused by then.
    refused: u64,
    at: Instant,
}

/// What Android was given, and what the user has seen.
#[derive(Debug)]
pub struct Notices {
    in_front: bool,
    /// The refusals that need no notification: the app's screen was in front, or their disk is gone.
    seen: Refusals,
    disks: Option<Note>,
    /// The one of the disks is due though it is the same.
    again: bool,
    refused: Option<Given>,
    /// When that one is due again for a refusal that came too soon after it.
    renew: Option<Instant>,
    /// When the last one was given.
    at: Option<Instant>,
}

impl Notices {
    pub const NONE: Notices = Notices {
        in_front: false,
        seen: Refusals::NONE,
        disks: None,
        again: false,
        refused: None,
        renew: None,
        at: None,
    };

    /// Whether the app's screen is @in_front, @refused having been refused by now.
    pub fn front(&mut self, in_front: bool, refused: Refusals) {
        // Told once more that it is not, nobody has seen anything.
        if self.in_front || in_front {
            self.seen = refused;
        }
        self.in_front = in_front;
        self.again |= in_front;
    }

    /// How long to wait at the time @now before [`Self::next`] is asked.
    pub fn rest(&self, now: Instant) -> Duration {
        let since = self.at.map(|at| now.saturating_duration_since(at));
        since.map_or(Duration::ZERO, |since| PACE.saturating_sub(since))
    }

    /// How long after the time @now [`Self::next`], which had nothing to give, has something without any news;
    /// None: never.
    pub fn held(&self, now: Instant) -> Option<Duration> {
        self.renew.map(|at| at.saturating_duration_since(now))
    }

    /// What Android is to be given at the time @now, with @snapshot being what the app knows; taken as given
    /// then. None: nothing, or not yet ([`Self::held`]).
    pub fn next(&mut self, snapshot: &Snapshot, now: Instant) -> Option<Notice> {
        let notice = self.due(snapshot, now);
        if notice.is_some() {
            self.at = Some(now);
        }
        notice
    }

    fn due(&mut self, snapshot: &Snapshot, now: Instant) -> Option<Notice> {
        // Once the engine stopped nothing can be read before the app starts again: nothing to keep it for.
        let is_held = |disk: &&Disk| disk.is_reached() && snapshot.stopped.is_none();
        let disks: Vec<&Disk> = snapshot.disks.iter().filter(is_held).collect();
        if self.in_front || disks.is_empty() {
            self.seen = snapshot.refused;
        }
        let note = note_of(&disks);
        let again = std::mem::take(&mut self.again) && note.is_some();
        if again || note != self.disks {
            self.disks.clone_from(&note);
            let id = Id::Disks;
            return Some(Notice { id, note });
        }
        self.renew = None;
        let id = Id::Refused;
        let Some(note) = refusal(snapshot, &self.seen) else {
            let was = self.refused.take();
            return was.map(|_| Notice { id, note: None });
        };
        let refused = total(&snapshot.refused);
        if let Some(given) = self.refused.as_ref().filter(|given| given.note == note) {
            let due = given.at + RENEW_AFTER;
            let is_new = given.refused != refused;
            if !is_new || now < due {
                self.renew = is_new.then_some(due);
                return None;
            }
        }
        self.refused = Some(Given {
            note: note.clone(),
            refused,
            at: now,
        });
        let note = Some(note);
        Some(Notice { id, note })
    }
}

fn total(refused: &Refusals) -> u64 {
    refused.unverified + refused.unchecked + refused.damaged
}

/// What is said of @disk. What asks for attention comes first: folded up, only the first line is seen.
fn lines(disk: &Disk) -> Vec<String> {
    let mut lines = Vec::new();
    lines.extend(disk.listed.and_then(|listed| listed.counts.line()));
    if disk.known() != DiskState::NoDamageRecorded {
        lines.extend(disk.state_text());
    }
    lines.extend(disk.note().map(String::from));
    lines.push(texts::basics(disk.size, &disk.access_text(false)));
    lines
}

/// The notification of @disks, those that are there; None if there is none.
fn note_of(disks: &[&Disk]) -> Option<Note> {
    let name = |disk: &Disk| one_line(&disk.title);
    let (title, text) = match disks {
        [] => return None,
        [disk] => (name(disk), lines(disk).join("\n")),
        several => {
            let one = |disk: &&Disk| texts::one_of_disks(&name(disk), &lines(disk).join(" "));
            let each: Vec<String> = several.iter().map(one).collect();
            (texts::disks(several.len()), each.join("\n"))
        }
    };
    let open = disks.iter().filter(|disk| disk.access == Access::Open);
    let button = |disk: &&Disk| {
        let does = if disks.len() > 1 {
            texts::of_disk(texts::NOTICE_OPEN, &name(disk))
        } else {
            texts::NOTICE_OPEN.to_string()
        };
        (does, disk.root_id.clone())
    };
    Some(Note {
        title,
        text,
        buttons: open.take(BUTTONS_MAX).map(button).collect(),
    })
}

/// The notification of what was refused since @seen, in the order in which the screen shows its warnings
/// ([`Screen::frame`](crate::screen::Screen::frame)). None if nothing was, or what was is of no more interest:
/// its disk is gone, or the option that the warning offers is on.
fn refusal(snapshot: &Snapshot, seen: &Refusals) -> Option<Note> {
    let now = &snapshot.refused;
    // Of a file whose disk is not known the notification stays until the last disk is gone.
    let is_there = |on: Option<u64>| {
        on.is_none_or(|open| snapshot.rescues.iter().any(|offer| offer.open == open))
    };
    let (title, text) = if now.unverified > seen.unverified && !snapshot.settings.unverified_too {
        (texts::NOTICE_UNVERIFIED, texts::NOTICE_UNVERIFIED_IS)
    } else if now.unchecked > seen.unchecked && is_there(now.unchecked_on) {
        (texts::NOTICE_UNVERIFIED, texts::NOTICE_UNCHECKED_IS)
    } else if now.damaged > seen.damaged && is_there(now.damaged_on) {
        (texts::NOTICE_NOT_WHOLE, texts::NOTICE_NOT_WHOLE_IS)
    } else {
        return None;
    };
    Some(Note {
        title: title.into(),
        text: text.into(),
        buttons: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::losses::{Count, Counts, Listed};
    use crate::rescue::Offer;
    use crate::settings::Settings;

    fn disk(id: &str, state: DiskState) -> Disk {
        Disk {
            root_id: id.into(),
            title: format!("Stick {id}"),
            device: "usb:1".into(),
            size: 15_376_318_464,
            access: Access::Open,
            state,
            not_removed_safely: false,
            listed: None,
        }
    }

    fn with(disks: Vec<Disk>) -> Snapshot {
        Snapshot {
            disks,
            ..Snapshot::default()
        }
    }

    fn sound() -> Snapshot {
        with(vec![disk("a", DiskState::NoDamageRecorded)])
    }

    /// What Android was given, and a clock.
    struct Test {
        notices: Notices,
        now: Instant,
    }

    impl Test {
        fn new() -> Test {
            Test {
                notices: Notices::NONE,
                now: Instant::now(),
            }
        }

        /// All that is due with @snapshot, each a second after the other.
        fn given(&mut self, snapshot: &Snapshot) -> Vec<Notice> {
            let mut given = Vec::new();
            while let Some(notice) = self.notices.next(snapshot, self.now) {
                self.now += PACE;
                given.push(notice);
                assert!(given.len() < 10, "no end: {given:?}");
            }
            given
        }

        /// The title of the one about a refused file, the only one due; "gone" if it goes, "" if none is due.
        fn refused(&mut self, snapshot: &Snapshot) -> String {
            let mut given = self.given(snapshot);
            assert!(given.len() < 2, "{given:?}");
            given.pop().map_or(String::new(), |notice| {
                assert_eq!(notice.id, Id::Refused);
                notice.note.map_or("gone".into(), |note| note.title)
            })
        }
    }

    fn note(snapshot: &Snapshot) -> Note {
        let given = Test::new().given(snapshot);
        let [notice] = &given[..] else {
            panic!("{given:?}");
        };
        assert_eq!(notice.id, Id::Disks);
        notice.note.clone().expect("shown")
    }

    #[test]
    fn a_disk_has_its_notification_from_the_open_to_the_close() {
        let mut test = Test::new();
        assert!(test.given(&Snapshot::default()).is_empty());
        let given = test.given(&sound());
        let java = [
            "disks",
            "Connected disks",
            "Stick a",
            "bcachefs, 15.3 GB, open, read-only",
            "Open",
            "a",
        ];
        assert_eq!(given.len(), 1);
        assert_eq!(given[0].to_java(), java);
        assert!(test.given(&sound()).is_empty(), "the same");
        // Pulled out, but not closed yet.
        let mut gone = sound();
        gone.disks[0].access = Access::Gone("why".into());
        let given = test.given(&gone);
        assert_eq!(given.len(), 1);
        assert_eq!(given[0].to_java(), ["disks"]);
        assert!(test.given(&Snapshot::default()).is_empty());
    }

    #[test]
    fn a_disk_that_does_not_open_or_that_nothing_can_be_read_from_does_not_keep_the_app() {
        let mut stopped = sound();
        stopped.stopped = Some("start the app again".into());
        let mut refused = sound();
        refused.disks[0].access = Access::CannotOpen("why".into());
        let closed = Snapshot {
            closed: sound().disks,
            ..Snapshot::default()
        };
        for snapshot in [stopped, refused, closed] {
            assert!(Test::new().given(&snapshot).is_empty(), "{snapshot:?}");
            let mut test = Test::new();
            test.given(&sound());
            let given = test.given(&snapshot);
            assert_eq!(given.len(), 1, "{snapshot:?}");
            assert_eq!(given[0].note, None);
        }
    }

    #[test]
    fn what_is_known_of_a_disk_comes_first_in_the_words_of_the_screen() {
        let mut snapshot = with(vec![disk("a", DiskState::DamageFound)]);
        let count = |met| Count { met, more: false };
        snapshot.disks[0].listed = Some(Listed {
            list: 1,
            counts: Counts {
                damaged: count(3),
                ..Counts::default()
            },
            changed: 0,
            earlier: None,
        });
        snapshot.disks[0].not_removed_safely = true;
        let damaged = texts::copy_first(texts::DAMAGE_FOUND);
        let want = [
            "So far: 3 files damaged.",
            &damaged,
            texts::NOT_REMOVED_SAFELY,
            "bcachefs, 15.3 GB, open, read-only",
        ];
        assert_eq!(note(&snapshot).text, want.join("\n"));
        // A newer count takes its place.
        let mut test = Test::new();
        test.given(&snapshot);
        if let Some(listed) = &mut snapshot.disks[0].listed {
            listed.counts.damaged = count(4);
        }
        let given = test.given(&snapshot);
        let text = given[0].note.as_ref().map(|note| note.text.as_str());
        assert!(text.is_some_and(|text| text.starts_with("So far: 4 files damaged.\n")));
    }

    #[test]
    fn a_locked_disk_is_shown_without_a_button() {
        let mut snapshot = sound();
        snapshot.disks[0].access = Access::Locked;
        let note = note(&snapshot);
        assert!(note.buttons.is_empty());
        assert_eq!(note.text, format!("bcachefs, 15.3 GB, {}", texts::LOCKED));
    }

    #[test]
    fn several_disks_share_one_notification_with_at_most_three_buttons() {
        let disks = |ids: &[&str]| {
            let of = |id: &&str| disk(id, DiskState::NoDamageRecorded);
            with(ids.iter().map(of).collect())
        };
        let two = note(&disks(&["a", "b"]));
        assert_eq!(two.title, "2 disks");
        assert_eq!(
            two.text,
            "Stick a: bcachefs, 15.3 GB, open, read-only\nStick b: bcachefs, 15.3 GB, open, read-only"
        );
        let button = |id: &str| (format!("Open: Stick {id}"), id.to_string());
        assert_eq!(two.buttons, [button("a"), button("b")]);
        let four = note(&disks(&["a", "b", "c", "d"]));
        assert_eq!(four.buttons.len(), 3);
    }

    #[test]
    fn a_label_cannot_break_out_of_its_line() {
        let mut snapshot = with(vec![
            disk("a", DiskState::NoDamageRecorded),
            disk("b", DiskState::NoDamageRecorded),
        ]);
        snapshot.disks[0].title = "x\ny\u{202e}z\0".into();
        let two = note(&snapshot);
        snapshot.disks.pop();
        let one = note(&snapshot);
        let clean = "x\u{fffd}y\u{fffd}z\u{fffd}";
        assert_eq!(one.title, clean);
        assert!(two.text.starts_with(&format!("{clean}: ")), "{}", two.text);
        assert_eq!(two.text.lines().count(), 2);
        assert_eq!(two.buttons[0].0, format!("Open: {clean}"));
    }

    #[test]
    fn a_disk_is_given_again_when_the_app_comes_to_the_front() {
        let mut test = Test::new();
        let snapshot = sound();
        test.given(&snapshot);
        test.notices.front(true, snapshot.refused);
        let given = test.given(&snapshot);
        assert_eq!(given.len(), 1, "Android may have refused it before");
        assert!(given[0].note.is_some());
        test.notices.front(false, snapshot.refused);
        assert!(test.given(&snapshot).is_empty());
        // Without a disk there is nothing to give.
        test.given(&Snapshot::default());
        test.notices.front(true, snapshot.refused);
        assert!(test.given(&Snapshot::default()).is_empty());
    }

    #[test]
    fn each_kind_of_refusal_has_the_words_of_its_warning() {
        let mut snapshot = sound();
        let mut test = Test::new();
        test.given(&snapshot);
        snapshot.refused.damaged = 1;
        assert_eq!(test.refused(&snapshot), texts::NOTICE_NOT_WHOLE);
        snapshot.refused.unchecked = 1;
        assert_eq!(test.refused(&snapshot), texts::NOTICE_UNVERIFIED);
        let text = |test: &Test| test.notices.refused.as_ref().map(|g| g.note.text.clone());
        assert_eq!(text(&test).as_deref(), Some(texts::NOTICE_UNCHECKED_IS));
        // The one that has something to decide comes first, as on the screen.
        snapshot.refused.unverified = 1;
        assert_eq!(test.refused(&snapshot), texts::NOTICE_UNVERIFIED);
        assert_eq!(text(&test).as_deref(), Some(texts::NOTICE_UNVERIFIED_IS));
        // Allowed meanwhile: nothing is left to decide, but the others are still there.
        snapshot.settings = Settings {
            unverified_too: true,
            ..Settings::default()
        };
        assert_eq!(test.refused(&snapshot), texts::NOTICE_UNVERIFIED);
        assert_eq!(text(&test).as_deref(), Some(texts::NOTICE_UNCHECKED_IS));
    }

    #[test]
    fn many_refusals_are_one_notification_renewed_now_and_then() {
        let mut snapshot = sound();
        let mut test = Test::new();
        test.given(&snapshot);
        let mut given = 0;
        for _ in 0..80 {
            snapshot.refused.damaged += 1;
            given += usize::from(!test.refused(&snapshot).is_empty());
            test.now += Duration::from_millis(100);
        }
        assert_eq!(given, 1, "in less than ten seconds");
        // The last of them is told without another one.
        let held = test.notices.held(test.now).expect("held back");
        assert!(held > Duration::ZERO && held < RENEW_AFTER, "{held:?}");
        test.now += held;
        assert_eq!(test.notices.held(test.now), Some(Duration::ZERO));
        assert!(!test.refused(&snapshot).is_empty(), "swiped away meanwhile");
        test.now += RENEW_AFTER;
        assert_eq!(test.refused(&snapshot), "", "nothing new was refused");
        assert_eq!(test.notices.held(test.now), None);
        // Nor is one waited for that the user has seen meanwhile.
        snapshot.refused.damaged += 1;
        assert!(!test.refused(&snapshot).is_empty());
        snapshot.refused.damaged += 1;
        assert_eq!(test.refused(&snapshot), "");
        assert!(test.notices.held(test.now).is_some());
        test.notices.front(true, snapshot.refused);
        test.given(&snapshot);
        assert_eq!(test.notices.held(test.now), None);
    }

    #[test]
    fn a_refusal_that_the_user_saw_or_sees_has_no_notification() {
        let mut snapshot = sound();
        let mut test = Test::new();
        test.notices.front(true, snapshot.refused);
        test.given(&snapshot);
        snapshot.refused.damaged = 1;
        assert_eq!(test.refused(&snapshot), "", "in front");
        // One of the last moment before it is left, not looked at here yet.
        snapshot.refused.damaged = 2;
        test.notices.front(false, snapshot.refused);
        assert_eq!(test.refused(&snapshot), "");
        snapshot.refused.damaged = 3;
        // Told again that the app is not in front.
        test.notices.front(false, snapshot.refused);
        assert_eq!(test.refused(&snapshot), texts::NOTICE_NOT_WHOLE);
        test.notices.front(true, snapshot.refused);
        let given = test.given(&snapshot);
        let ids: Vec<_> = given.iter().map(|n| (n.id, n.note.is_some())).collect();
        assert_eq!(ids, [(Id::Disks, true), (Id::Refused, false)], "seen");
    }

    #[test]
    fn a_refusal_goes_with_its_disk() {
        let offer = |open| Offer {
            root_id: "id".into(),
            open,
            on: None,
        };
        let mut snapshot = with(vec![
            disk("a", DiskState::DamageFound),
            disk("b", DiskState::DamageFound),
        ]);
        snapshot.rescues = vec![offer(1), offer(2)];
        let mut test = Test::new();
        test.given(&snapshot);
        snapshot.refused.damaged = 1;
        snapshot.refused.damaged_on = Some(2);
        assert_eq!(test.refused(&snapshot), texts::NOTICE_NOT_WHOLE);
        snapshot.rescues.pop();
        assert_eq!(test.refused(&snapshot), "gone", "the other disk is there");
        // Of one that is not known it goes with the last disk, and does not come back with another.
        snapshot.refused.unverified = 1;
        assert_eq!(test.refused(&snapshot), texts::NOTICE_UNVERIFIED);
        let none = Snapshot {
            refused: snapshot.refused,
            ..Snapshot::default()
        };
        let gone: Vec<_> = test.given(&none).iter().map(Notice::to_java).collect();
        assert_eq!(gone, [["disks"], ["refused"]]);
        let given = test.given(&snapshot);
        assert_eq!(given.len(), 1, "{given:?}");
        assert_eq!(given[0].id, Id::Disks);
    }

    #[test]
    fn two_notifications_come_a_second_apart() {
        let mut test = Test::new();
        assert_eq!(test.notices.rest(test.now), Duration::ZERO, "none yet");
        assert!(test.notices.next(&sound(), test.now).is_some());
        assert_eq!(test.notices.rest(test.now), PACE);
        let half = PACE / 2;
        assert_eq!(test.notices.rest(test.now + half), half);
        assert_eq!(test.notices.rest(test.now + 2 * PACE), Duration::ZERO);
    }
}
