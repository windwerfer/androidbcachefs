// SPDX-License-Identifier: GPL-2.0-only
//! From a snapshot to the screen (`screen`), drawn and pressed without a graphics chip
//! (tools/ui-sim). No engine runs.

use abfs_app::api;
use abfs_app::error::{AppError, Kind};
use abfs_app::losses::{Count, Counts, Entry, Listed, Missing, Part, What};
use abfs_app::rescue::{Offer, Rescue};
use abfs_app::screen::Screen;
use abfs_app::state::{Access, Disk, DiskState, Failure, Snapshot};
use abfs_fs_read::{Cause, Doubt, DoubtKind, SubvolInum};
use abfs_ui::egui::{Context, RawInput, Theme, vec2};
use abfs_ui::{Action, PAGE, Warning, texts};
use abfs_ui_sim::{Device, Draw, Frame};

struct Test {
    device: Device,
    screen: Screen,
    snapshot: Snapshot,
    /// The whole list.
    losses: Option<Part>,
    /// How often the list was copied.
    copies: usize,
}

/// One whose clock begins at 0.
fn device() -> Device {
    let font = epaint_default_fonts::UBUNTU_LIGHT;
    Device::new(font, vec2(400.0, 20_000.0), 1.0, Theme::Light)
}

impl Test {
    fn new(snapshot: Snapshot) -> Test {
        Test {
            device: device(),
            screen: Screen::default(),
            snapshot,
            losses: None,
            copies: 0,
        }
    }

    /// @f on the device and what draws on it.
    fn with<T>(&mut self, f: impl FnOnce(&mut Device, &mut Draw<'_>) -> T) -> T {
        let (screen, snapshot) = (&mut self.screen, &self.snapshot);
        let (losses, copies) = (&self.losses, &mut self.copies);
        let mut draw = |ctx: &Context, input: RawInput| {
            screen.frame(ctx, input, 1.0, snapshot, |list, first, most| {
                assert_eq!((list, most), (5, PAGE));
                *copies += 1;
                losses.as_ref().map(|whole| {
                    let first = if first < whole.total { first } else { 0 };
                    let entries = whole.entries.iter().skip(first).take(most);
                    Part {
                        first,
                        entries: entries.cloned().collect(),
                        ..whole.clone()
                    }
                })
            })
        };
        f(&mut self.device, &mut draw)
    }

    fn settle(&mut self) -> Frame {
        self.with(|device, draw| device.settle(draw))
    }

    fn wait(&mut self, seconds: f64) -> Frame {
        self.with(|device, draw| device.wait(seconds, draw))
    }

    fn press(&mut self, name: &str) -> Vec<Action> {
        self.with(|device, draw| device.press(name, draw))
    }
}

fn disk(access: Access, state: DiskState) -> Disk {
    Disk {
        root_id: "id".into(),
        title: "Backup".into(),
        device: "usb:1".into(),
        size: 0,
        access,
        state,
        not_removed_safely: false,
        listed: None,
    }
}

fn counts(damaged: u64, unverified: u64) -> Counts {
    let count = |met| Count { met, more: false };
    Counts {
        damaged: count(damaged),
        unverified: count(unverified),
        ..Counts::default()
    }
}

fn listed(counts: Counts) -> Option<Listed> {
    Some(Listed {
        list: 5,
        counts,
        // As good as a number of changes for lists that only these tests make.
        changed: counts.damaged.met,
        earlier: None,
    })
}

fn entry(inum: u64, what: What, kind: Kind, path: Option<&str>) -> Entry {
    Entry {
        inum: SubvolInum { subvol: 1, inum },
        what,
        path: path.map(String::from),
        kind,
        cause: Cause::Other,
        unchecked: false,
        missing: None,
    }
}

fn whole(counts: Counts, entries: Vec<Entry>) -> Option<Part> {
    Some(Part {
        counts,
        total: entries.len(),
        first: 0,
        entries,
    })
}

fn open_with(counts: Counts) -> Snapshot {
    let mut disk = disk(Access::Open, DiskState::DamageFound);
    disk.listed = listed(counts);
    Snapshot {
        disks: vec![disk],
        ..Snapshot::default()
    }
}

#[test]
fn each_access_is_told_and_only_an_open_disk_can_be_opened() {
    for (access, says) in [
        (Access::Open, texts::OPEN.to_string()),
        (Access::Locked, texts::LOCKED.to_string()),
        (Access::Gone("why".into()), texts::gone("why")),
    ] {
        let can_open = access == Access::Open;
        let mut test = Test::new(Snapshot {
            disks: vec![disk(access, DiskState::NoDamageRecorded)],
            ..Snapshot::default()
        });
        let frame = test.settle();
        assert!(frame.has_text(&says), "{}", frame.text());
        assert!(frame.has_text("Backup") && frame.has_text("id on usb:1"));
        assert!(!frame.has_text(texts::NO_DISK));
        assert_eq!(
            frame.control(texts::OPEN_FILES).is_some(),
            can_open,
            "{says}"
        );
    }
}

#[test]
fn an_open_disk_is_asked_for_by_its_root_unless_the_engine_stopped() {
    let mut test = Test::new(open_with(counts(0, 0)));
    assert_eq!(
        test.press(texts::OPEN_FILES),
        [Action::OpenFiles("id".into())]
    );
    test.snapshot.stopped = Some("start the app again".into());
    let frame = test.settle();
    assert!(frame.has_text("start the app again"), "{}", frame.text());
    assert!(frame.control(texts::OPEN_FILES).is_none());
    assert!(frame.has_text(texts::STOPPED) && !frame.has_text(texts::OPEN));
}

#[test]
fn what_is_known_beside_the_open_disks_is_told() {
    let mut refused = disk(Access::CannotOpen("why".into()), DiskState::DamageRecorded);
    refused.not_removed_safely = true;
    let mut closed = disk(Access::Closed, DiskState::NoDamageRecorded);
    closed.listed = listed(counts(1, 30_000));
    let mut test = Test::new(Snapshot {
        opening: vec!["usb:2".into()],
        closed: vec![closed],
        failure: Some(Failure::Disk(refused)),
        ..Snapshot::default()
    });
    let frame = test.settle();
    for text in [
        "Opening usb:2 ...",
        "closed",
        "1 file damaged",
        "30000 files cannot be verified",
        "cannot be opened: why",
        texts::DAMAGE_RECORDED,
        texts::NOT_REMOVED_SAFELY,
    ] {
        assert!(frame.has_text(text), "{text}: {}", frame.text());
    }
    assert!(
        !frame.has_text(texts::NO_DAMAGE_RECORDED),
        "of a closed disk"
    );
    assert!(
        !frame.text().contains(texts::COPY_FIRST),
        "none of its files can be copied: {}",
        frame.text()
    );

    let mut test = Test::new(Snapshot {
        failure: Some(Failure::Other {
            why: "a\n\u{202e}b".into(),
            device: "usb:3".into(),
        }),
        ..Snapshot::default()
    });
    let frame = test.settle();
    for text in [
        texts::NO_DISK,
        texts::LAST_FAILURE,
        "a\u{fffd}\u{fffd}b",
        "usb:3",
    ] {
        assert!(frame.has_text(text), "{text}: {}", frame.text());
    }

    let mut test = Test::new(open_with(counts(1, 0)));
    let frame = test.settle();
    let advised = "Damage found while reading. Copy your files to another disk before you try to \
                   repair this one.";
    assert!(frame.has_text(advised), "{}", frame.text());
}

#[test]
fn a_usb_device_that_was_not_opened_is_the_last_failure() {
    for (allowed, why) in [
        (false, "access to the device was not allowed"),
        (true, "Android gave no connection to the device"),
    ] {
        api::not_opened("/dev/bus/usb/001/002", allowed);
        let frame = Test::new(api::snapshot()).settle();
        for text in [texts::LAST_FAILURE, why, "usb:/dev/bus/usb/001/002"] {
            assert!(frame.has_text(text), "{text}: {}", frame.text());
        }
    }
}

#[test]
fn a_list_says_what_is_wrong_with_each_file_and_folder() {
    let mut test = Test::new(open_with(counts(1, 1)));
    let mut torn = entry(2, What::File, Kind::Damaged, Some("/a/b/torn\n.jpg"));
    torn.missing = Some(Missing {
        bytes: 512,
        more: true,
        whole: false,
    });
    let mut unchecked = entry(7, What::File, Kind::Unverified, Some("/holes"));
    unchecked.unchecked = true;
    let mut copied = Entry {
        path: Some("/copied".into()),
        ..unchecked.clone()
    };
    copied.inum.inum = 8;
    copied.missing = Some(Missing {
        bytes: 0,
        more: true,
        whole: true,
    });
    let mut met = counts(1, 1);
    met.unread.more = true;
    let entries = vec![
        entry(1, What::Folder, Kind::Damaged, Some("/")),
        torn,
        entry(3, What::File, Kind::Unverified, Some("/top.txt")),
        entry(4, What::File, Kind::Io, Some("somewhere/x")),
        entry(5, What::File, Kind::Unverified, Some("alone")),
        entry(6, What::File, Kind::Damaged, None),
        unchecked,
        copied,
    ];
    test.losses = whole(met, entries);
    assert_eq!(test.press(texts::SHOW_LIST), []);
    let frame = test.settle();
    let missing = texts::missing(texts::IS_DAMAGED, 512, true);
    let not_told = texts::missing(texts::IS_UNVERIFIED, 0, true);
    let below = texts::below_unknown("somewhere");
    let unnamed = texts::unnamed(texts::FILE, 6);
    for text in [
        "/",
        texts::MAY_MISS_ENTRIES,
        "torn\u{fffd}.jpg",
        "in /a/b",
        &missing,
        "top.txt",
        "in /",
        texts::IS_UNVERIFIED,
        "x",
        &below,
        texts::IS_NOT_READ,
        "alone",
        &unnamed,
        texts::IS_DAMAGED,
        "holes",
        texts::IS_UNCHECKED,
        texts::LIST_FULL,
        "id on usb:1",
        texts::OPEN,
    ] {
        assert!(frame.has_text(text), "{text}: {}", frame.text());
    }
    // Each below its own name.
    for (name, wrong) in [
        ("top.txt", texts::IS_UNVERIFIED),
        ("holes", texts::IS_UNCHECKED),
        ("copied", not_told.as_str()),
    ] {
        let mut below = frame.texts.iter().skip_while(|t| t.text != name).skip(1);
        assert_eq!(below.next().map(|t| t.text.as_str()), Some(wrong), "{name}");
    }
}

/// A list of @files damaged files.
fn list_of(files: usize) -> Option<Part> {
    let file = |i| entry(i as u64, What::File, Kind::Damaged, Some("/f"));
    whole(counts(files as u64, 0), (0..files).map(file).collect())
}

#[test]
fn a_page_is_copied_when_it_is_opened_and_when_the_list_changed() {
    let mut test = Test::new(open_with(counts(PAGE as u64 + 1, 0)));
    test.losses = list_of(PAGE + 1);
    test.settle();
    assert_eq!(test.copies, 0, "no list is open");
    test.press(texts::SHOW_LIST);
    test.press(texts::LATER);
    let frame = test.settle();
    assert_eq!(test.copies, 2, "one for each page");
    assert!(frame.has_text(&texts::part_of(PAGE + 1, PAGE + 1, PAGE + 1)));
    test.wait(3.0);
    assert_eq!(test.copies, 2, "nothing changed");

    test.snapshot = open_with(counts(2, 0));
    test.losses = list_of(2);
    let frame = test.settle();
    assert_eq!(test.copies, 3);
    assert!(frame.has_text(&texts::part_of(1, 2, 2)), "{}", frame.text());

    // Its disk is told of no more.
    test.snapshot = Snapshot::default();
    assert!(test.settle().has_text(texts::LIST_GONE));
}

#[test]
fn a_list_that_changes_all_the_time_is_copied_once_a_second() {
    let mut test = Test::new(open_with(counts(1, 0)));
    test.losses = list_of(1);
    test.press(texts::SHOW_LIST);
    test.wait(2.0);
    assert_eq!(test.copies, 1);
    // For ten seconds, another change in each frame.
    for files in 2..=200 {
        test.snapshot = open_with(counts(files, 0));
        test.losses = list_of(files as usize);
        test.with(|device, draw| device.frame(Vec::new(), draw));
    }
    assert!((9..=12).contains(&test.copies), "{}", test.copies);
    // And the last one is shown without another change.
    let frame = test.wait(1.5);
    assert!(
        frame.has_text(&texts::part_of(1, PAGE, 200)),
        "{}",
        frame.text()
    );
}

#[test]
fn a_clock_that_went_back_does_not_keep_an_old_list() {
    let mut test = Test::new(open_with(counts(1, 0)));
    test.losses = list_of(1);
    test.wait(10.0);
    test.press(texts::SHOW_LIST);
    test.settle();
    assert_eq!(test.copies, 1);
    test.snapshot = open_with(counts(2, 0));
    test.losses = list_of(2);
    test.device = device();
    let frame = test.settle();
    assert_eq!(test.copies, 2);
    assert!(frame.has_text(&texts::part_of(1, 2, 2)), "{}", frame.text());
}

#[test]
fn a_list_that_is_not_the_newest_asks_for_another_frame() {
    let mut test = Test::new(open_with(counts(1, 0)));
    test.losses = list_of(1);
    test.press(texts::SHOW_LIST);
    test.wait(2.0);
    // Two changes: the first is copied at once, the second later.
    for files in [2, 3] {
        test.snapshot = open_with(counts(files, 0));
        test.losses = list_of(files as usize);
        test.with(|device, draw| device.frame(Vec::new(), draw));
    }
    let input = RawInput::default();
    let (snapshot, whole) = (&test.snapshot, &test.losses);
    let losses = |_, _, _| whole.clone();
    let ctx = &test.device.ctx;
    let (output, _) = test.screen.frame(ctx, input, 1.0, snapshot, losses);
    let delay = output
        .viewport_output
        .values()
        .map(|v| v.repaint_delay)
        .min();
    output.drop_without_applying_deltas();
    let second = std::time::Duration::from_secs(1);
    assert!(delay.is_some_and(|delay| delay <= second), "{delay:?}");
}

/// The setting is the app's own ([`api::set_unverified_too`]), so one test has all that changes it.
#[test]
fn the_setting_is_the_one_of_the_app() {
    let mut test = Test::new(api::snapshot());
    test.press(texts::SETTINGS);
    let press = |test: &mut Test, name: &str| {
        let asked = test.press(name);
        test.snapshot = api::snapshot();
        asked
    };
    let on = |test: &mut Test| {
        let shown = test
            .settle()
            .control(texts::UNVERIFIED_TOO)
            .and_then(|c| c.on);
        assert_eq!(shown, Some(api::snapshot().settings.unverified_too));
        api::snapshot().settings.unverified_too
    };
    assert!(!on(&mut test), "off at first");
    let asked = press(&mut test, texts::UNVERIFIED_TOO);
    assert_eq!(asked, [Action::SetUnverifiedToo(true)]);
    assert!(on(&mut test));
    press(&mut test, texts::UNVERIFIED_TOO);
    assert!(!on(&mut test));

    test.screen.warn(Warning::Unverified);
    assert_eq!(press(&mut test, texts::CANCEL), [Action::CloseWarning]);
    assert!(!on(&mut test));
    test.screen.resumed();
    test.screen.warn(Warning::Unchecked(None));
    assert!(test.settle().control(texts::OPEN_ANYWAY).is_none());
    assert_eq!(press(&mut test, texts::CLOSE), [Action::CloseWarning]);
    assert!(!on(&mut test));
    test.screen.resumed();
    test.screen.warn(Warning::Unverified);
    test.wait(1.0);
    let asked = press(&mut test, texts::OPEN_ANYWAY);
    assert_eq!(asked, [Action::SetUnverifiedToo(true)]);
    assert!(on(&mut test));
    // Set by somebody else.
    api::set_unverified_too(false);
    test.snapshot = api::snapshot();
    assert!(!on(&mut test));
}

#[test]
fn the_appearance_stays_as_the_user_set_it() {
    let mut test = Test::new(api::snapshot());
    test.press(texts::SETTINGS);
    test.press(texts::DARK);
    test.snapshot = api::snapshot();
    let dark = test.settle().control(texts::DARK).and_then(|c| c.on);
    assert_eq!(dark, Some(true));
}

/// The refusal of a file for a doubt of this kind, as the app makes it; the option opens the file if it can
/// at all.
fn refusal(kind: DoubtKind, unchecked: bool) -> AppError {
    let doubt = Doubt {
        unchecked,
        ..Doubt::new(kind, "why")
    };
    AppError::doubted("id", &doubt).with_liftable(kind == DoubtKind::Unverified && !unchecked)
}

#[test]
fn a_refused_open_brings_its_own_warning() {
    use DoubtKind::{Damaged, Unread, Unverified};
    let allow = [texts::OPEN_ANYWAY, texts::CANCEL];
    let cases: [(Vec<AppError>, &[&str]); 5] = [
        (vec![refusal(Unverified, false)], &allow[..]),
        (vec![refusal(Unverified, true)], &[texts::CLOSE]),
        (
            vec![refusal(Unverified, false), refusal(Unverified, true)],
            &allow,
        ),
        (
            vec![refusal(Unverified, true), refusal(Unverified, false)],
            &allow,
        ),
        (
            vec![
                // As of a folder that was asked for as a file.
                AppError::new(Kind::Unverified, "no file"),
                refusal(Damaged, false),
                refusal(Damaged, true),
                refusal(Unread, true),
            ],
            &[texts::SETTINGS],
        ),
    ];
    for (refusals, buttons) in cases {
        let mut test = Test::new(Snapshot::default());
        test.settle();
        for e in &refusals {
            test.snapshot.refused.count(e);
        }
        let frame = test.settle();
        let names: Vec<&str> = frame.controls.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, buttons, "{refusals:?}");
    }
}

/// A damaged disk that can have the rescue place, which is @on. The app itself has no such disk.
fn rescuable(on: Option<Rescue>) -> Snapshot {
    Snapshot {
        rescues: vec![Offer {
            root_id: "id".into(),
            open: 9,
            on,
        }],
        ..open_with(counts(1, 0))
    }
}

#[test]
fn only_a_disk_that_is_offered_the_rescue_and_can_be_read_shows_it() {
    let has = |snapshot: &Snapshot| {
        let frame = Test::new(snapshot.clone()).settle();
        let shows = [texts::RESCUE, texts::SHOW_RESCUED];
        shows.map(|name| frame.control(name).is_some())
    };
    assert_eq!(has(&open_with(counts(0, 0))), [false; 2]);
    assert_eq!(has(&rescuable(None)), [true, false]);
    let mut on = rescuable(Some(Rescue::default()));
    assert_eq!(has(&on), [false, true]);
    on.stopped = Some("start the app again".into());
    assert_eq!(has(&on), [false; 2], "nothing is read any more");
    on.stopped = None;
    on.rescues[0].root_id = "other".into();
    assert_eq!(has(&on), [false; 2]);
    // An earlier state of the same disk has the same id.
    on.rescues[0].root_id = "id".into();
    on.disks[0].access = Access::Gone("why".into());
    assert_eq!(has(&on), [false; 2]);
}

#[test]
fn a_rescue_of_a_disk_that_the_app_has_no_more_does_not_begin_and_says_so() {
    let mut test = Test::new(rescuable(None));
    test.press(texts::RESCUE);
    test.wait(1.0);
    let asked = test.press(texts::SHOW_RESCUED);
    assert!(
        matches!(&asked[..], [Action::StartRescue { open: 9, root }] if root == "id:zeroes"),
        "no file browser: {asked:?}"
    );
    test.snapshot = Snapshot::default();
    let frame = test.settle();
    assert!(frame.has_text(texts::RESCUE_GONE), "{}", frame.text());
    assert_eq!(test.press(texts::CLOSE), [Action::CloseWarning]);
}

#[test]
fn a_damaged_file_that_was_refused_brings_its_warning_and_a_disk_that_is_gone_none() {
    for (kind, warns) in [
        (Kind::Damaged, true),
        (Kind::Unread, true),
        (Kind::Gone, false),
        (Kind::Timeout, false),
        (Kind::KeyNeeded, false),
    ] {
        let mut test = Test::new(rescuable(None));
        test.settle();
        let e = AppError::new(kind, "why").with_place(Some(9));
        assert_eq!(test.snapshot.refused.count(&e), warns, "{kind:?}");
        let frame = test.settle();
        assert_eq!(frame.has_text(texts::NOT_WHOLE_RESCUE), warns, "{kind:?}");
    }
}

#[test]
fn a_refused_file_leads_to_the_rescue_of_its_own_disk_only() {
    // Two disks with the same label; the second one can have the rescue as the open 10.
    let mut two = rescuable(None);
    let mut other = two.disks[0].clone();
    other.root_id = "other".into();
    two.disks.push(other);
    two.rescues.push(Offer {
        root_id: "other".into(),
        open: 10,
        on: None,
    });
    for (e, alone, offered) in [
        (
            refusal(DoubtKind::Damaged, false),
            texts::NOT_WHOLE_IS,
            texts::NOT_WHOLE_RESCUE,
        ),
        (
            refusal(DoubtKind::Unverified, true),
            texts::UNCHECKED_IS,
            texts::UNCHECKED_RESCUE,
        ),
    ] {
        for (place, root) in [(9, "id:zeroes"), (10, "other:zeroes")] {
            let mut test = Test::new(two.clone());
            test.settle();
            test.snapshot
                .refused
                .count(&e.clone().with_place(Some(place)));
            let frame = test.settle();
            assert!(frame.has_text(offered), "{place}: {}", frame.text());
            let names: Vec<&str> = frame.controls.iter().map(|c| c.name.as_str()).collect();
            let [rescue, texts::CLOSE] = names[..] else {
                panic!("{place}: {names:?}");
            };
            test.press(rescue);
            test.wait(1.0);
            let asked = test.press(texts::SHOW_RESCUED);
            assert!(
                matches!(&asked[..], [Action::StartRescue { open, root: of }]
                    if *open == place && of == root),
                "{place}: {asked:?}"
            );
        }
        // Its disk is gone, and the other one has nothing of it.
        let mut test = Test::new(two.clone());
        test.settle();
        test.snapshot.refused.count(&e.with_place(Some(8)));
        let frame = test.settle();
        assert!(frame.has_text(alone), "{}", frame.text());
        assert_eq!(frame.controls.len(), 1, "Close alone");
    }
}

#[test]
fn refusals_that_go_on_bring_no_second_warning_until_the_user_is_back() {
    let mut test = Test::new(Snapshot {
        disks: vec![disk(Access::Open, DiskState::DamageFound)],
        ..Snapshot::default()
    });
    let e = refusal(DoubtKind::Unverified, false);
    let warned = |test: &mut Test| test.settle().has_text(texts::WARNING);
    // Unplugged and plugged in again, or the app left and opened again.
    for replugged in [false, true] {
        // Also what is refused while the warning is open.
        test.snapshot.refused.count(&e);
        assert!(warned(&mut test));
        test.snapshot.refused.count(&e);
        assert_eq!(test.press(texts::CANCEL), [Action::CloseWarning]);
        for _ in 0..20 {
            test.snapshot.refused.count(&e);
            assert!(!warned(&mut test), "another app tries again");
        }
        assert!(test.settle().has_text(texts::REFUSED));
        if replugged {
            let disks = std::mem::take(&mut test.snapshot.disks);
            assert!(!warned(&mut test));
            test.snapshot.disks = disks;
        } else {
            test.screen.resumed();
        }
        assert!(!warned(&mut test), "nothing new was refused");
    }
    // Allowed in the settings before the user saw it.
    test.snapshot.refused.count(&e);
    test.snapshot.settings.unverified_too = true;
    assert!(!warned(&mut test));
}

#[test]
fn settings_that_are_not_saved_are_told() {
    let mut test = Test::new(Snapshot::default());
    assert!(!test.settle().has_text(texts::NOT_SAVED));
    test.snapshot.unsaved = true;
    assert!(test.settle().has_text(texts::NOT_SAVED));
}

#[test]
fn an_earlier_state_of_a_disk_is_told_beside_the_disk() {
    let mut earlier = disk(Access::Superseded, DiskState::DamageFound);
    earlier.not_removed_safely = true;
    earlier.listed = listed(counts(1, 0));
    let mut now = disk(Access::Open, DiskState::NoDamageRecorded);
    now.listed = Some(Listed {
        list: 6,
        counts: Counts::default(),
        changed: 0,
        earlier: None,
    });
    let mut test = Test::new(Snapshot {
        disks: vec![now],
        closed: vec![earlier],
        ..Snapshot::default()
    });
    test.losses = list_of(1);
    let frame = test.settle();
    for text in [texts::SUPERSEDED, texts::DAMAGE_THEN, texts::OPEN] {
        assert!(frame.has_text(text), "{text}: {}", frame.text());
    }
    for text in [texts::DAMAGE_FOUND, texts::NOT_REMOVED_SAFELY] {
        assert!(!frame.text().contains(text), "{text}: {}", frame.text());
    }
    // The one button of each: the disk's files, and the list of its earlier state.
    let opened = [Action::OpenFiles("id".into())];
    assert_eq!(test.press(texts::OPEN_FILES), opened);
    assert_eq!(test.press(texts::SHOW_LIST), []);
    assert!(test.settle().has_text(texts::SUPERSEDED));
}

#[test]
fn a_disk_that_does_not_open_again_is_told_once_with_its_list() {
    let mut refused = disk(Access::CannotOpen("why".into()), DiskState::DamageFound);
    refused.listed = listed(counts(1, 0));
    let mut closed = disk(Access::Closed, DiskState::DamageFound);
    // It has grown since.
    closed.listed = listed(counts(2, 0));
    let mut test = Test::new(Snapshot {
        closed: vec![closed],
        failure: Some(Failure::Disk(refused)),
        ..Snapshot::default()
    });
    test.losses = list_of(2);
    let frame = test.settle();
    let names = frame.texts.iter().filter(|t| t.text == "Backup").count();
    assert_eq!(names, 1, "{}", frame.text());
    assert!(frame.has_text("2 files damaged"), "{}", frame.text());
    assert!(!frame.has_text(texts::CLOSED), "{}", frame.text());
    test.press(texts::SHOW_LIST);
    let frame = test.settle();
    for text in ["cannot be opened: why", &texts::part_of(1, 2, 2)] {
        assert!(frame.has_text(text), "{text}: {}", frame.text());
    }
}

#[test]
fn a_disk_that_goes_while_the_warning_is_shown_changes_the_screen_behind_it() {
    let mut test = Test::new(open_with(counts(1, 0)));
    test.losses = list_of(1);
    test.press(texts::SHOW_LIST);
    for (snapshot, shows) in [
        (
            Snapshot {
                disks: vec![Disk {
                    listed: listed(counts(1, 0)),
                    ..disk(Access::Gone("why".into()), DiskState::DamageFound)
                }],
                ..Snapshot::default()
            },
            texts::gone("why"),
        ),
        (Snapshot::default(), texts::LIST_GONE.to_string()),
    ] {
        test.screen.resumed();
        test.screen.warn(Warning::Unverified);
        test.settle();
        test.snapshot = snapshot;
        let frame = test.settle();
        assert!(frame.has_text(texts::WARNING), "{}", frame.text());
        assert!(!frame.has_text(&shows), "{}", frame.text());
        assert_eq!(test.press(texts::CANCEL), [Action::CloseWarning]);
        let frame = test.settle();
        assert!(frame.has_text(&shows), "{shows}: {}", frame.text());
    }
}

#[test]
fn the_report_that_is_shared_is_the_one_that_was_read() {
    use abfs_android_glue::{Priority, log};
    /// The report on the screen as it is shared, held against what is shown.
    fn shared(test: &mut Test) -> String {
        let frame = test.settle();
        let other = [texts::REPORT, texts::SHARE, texts::ABOUT_FULL];
        let shown = frame.texts.iter().map(|t| t.text.as_str());
        let shown: Vec<&str> = shown.filter(|t| !other.contains(t)).collect();
        let asked = test.press(texts::SHARE);
        let [Action::ShareText(text)] = asked.as_slice() else {
            panic!("{asked:?}");
        };
        let lines = text.lines().filter(|line| !line.is_empty());
        assert_eq!(shown, lines.collect::<Vec<_>>());
        text.to_string()
    }
    let mut test = Test::new(Snapshot::default());
    log(Priority::Info, "written before the report");
    test.press(texts::SETTINGS);
    for (form, asked, title) in [
        (
            texts::REPORT_DEFAULT,
            abfs_ui::Form::Default,
            "androidbcachefs: report\n",
        ),
        (
            texts::REPORT_FULL,
            abfs_ui::Form::Full,
            "androidbcachefs: full report\n",
        ),
    ] {
        test.press(form);
        assert_eq!(test.press(texts::READ), [Action::Read(asked)]);
        let later = format!("written while {title:?} was read");
        log(Priority::Info, &later);
        test.wait(1.0);
        let text = shared(&mut test);
        assert!(text.starts_with(title), "{text}");
        assert!(text.contains("written before the report"), "{text}");
        assert!(!text.contains(&later), "{text}");
        test.press(texts::BACK);
        // Opened again it is a new one.
        test.press(texts::READ);
        assert!(shared(&mut test).contains(&later));
        test.press(texts::BACK);
    }
}

#[test]
fn the_form_of_the_report_is_the_one_chosen() {
    use abfs_app::report::Form;
    assert_eq!(Form::from(abfs_ui::Form::Default), Form::Default);
    assert_eq!(Form::from(abfs_ui::Form::Full), Form::Full);
}
