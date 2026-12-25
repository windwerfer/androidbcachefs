// SPDX-License-Identifier: GPL-2.0-only
//! From a snapshot to the screen (`screen`), drawn and pressed without a graphics chip
//! (tools/ui-sim). No engine runs.

use abfs_app::error::Kind;
use abfs_app::losses::{Count, Counts, Entry, Listed, Losses, What};
use abfs_app::screen::Screen;
use abfs_app::state::{Access, Disk, DiskState, Failure, Snapshot};
use abfs_fs_read::{Cause, SubvolInum};
use abfs_ui::egui::{Context, RawInput, Theme, vec2};
use abfs_ui::{Action, PAGE, texts};
use abfs_ui_sim::{Device, Draw, Frame};

struct Test {
    device: Device,
    screen: Screen,
    snapshot: Snapshot,
    losses: Option<Losses>,
    /// How often the list was copied.
    copies: usize,
}

impl Test {
    fn new(snapshot: Snapshot) -> Test {
        let font = epaint_default_fonts::UBUNTU_LIGHT;
        Test {
            device: Device::new(font, vec2(400.0, 20_000.0), 1.0, Theme::Light),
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
            screen.frame(ctx, input, 1.0, snapshot, |list| {
                assert_eq!(list, 5);
                *copies += 1;
                losses.clone()
            })
        };
        f(&mut self.device, &mut draw)
    }

    fn settle(&mut self) -> Frame {
        self.with(|device, draw| device.settle(draw))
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
        missing: None,
    }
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
}

#[test]
fn a_list_says_what_is_wrong_with_each_file_and_folder() {
    let mut test = Test::new(open_with(counts(1, 1)));
    let mut torn = entry(2, What::File, Kind::Damaged, Some("/a/b/torn\n.jpg"));
    torn.missing = Some(512);
    test.losses = Some(Losses {
        counts: counts(1, 1),
        entries: vec![
            entry(1, What::Folder, Kind::Damaged, Some("/")),
            torn,
            entry(3, What::File, Kind::Unverified, Some("/top.txt")),
            entry(4, What::File, Kind::Io, Some("somewhere/x")),
            entry(5, What::File, Kind::Unverified, Some("alone")),
            entry(6, What::File, Kind::Damaged, None),
        ],
    });
    assert_eq!(test.press(texts::SHOW_LIST), []);
    let frame = test.settle();
    let missing = texts::missing(texts::IS_DAMAGED, 512);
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
    ] {
        assert!(frame.has_text(text), "{text}: {}", frame.text());
    }
}

#[test]
fn a_list_is_copied_when_it_is_opened_and_when_it_grew() {
    let list = |files: u64| Losses {
        counts: counts(files, 0),
        entries: (0..files)
            .map(|i| entry(i, What::File, Kind::Damaged, Some("/f")))
            .collect(),
    };
    let more = PAGE as u64 + 1;
    let mut test = Test::new(open_with(counts(more, 0)));
    test.losses = Some(list(more));
    test.settle();
    assert_eq!(test.copies, 0, "no list is open");
    test.press(texts::SHOW_LIST);
    test.press(texts::LATER);
    let frame = test.settle();
    assert_eq!(test.copies, 1);
    assert!(frame.has_text(&texts::part_of(PAGE + 1, PAGE + 1, PAGE + 1)));

    test.snapshot = open_with(counts(2, 0));
    test.losses = Some(list(2));
    let frame = test.settle();
    assert_eq!(test.copies, 2);
    assert!(frame.has_text(&texts::part_of(1, 2, 2)), "{}", frame.text());

    // Its disk is told of no more.
    test.snapshot = Snapshot::default();
    assert!(test.settle().has_text(texts::LIST_GONE));
}

#[test]
fn a_setting_stays_as_the_user_set_it() {
    let mut test = Test::new(Snapshot::default());
    test.press(texts::SETTINGS);
    let on = |test: &mut Test, name: &str| test.settle().control(name).and_then(|c| c.on);
    assert_eq!(
        on(&mut test, texts::UNVERIFIED_TOO),
        Some(false),
        "off at first"
    );
    assert_eq!(
        test.press(texts::UNVERIFIED_TOO),
        [Action::SetUnverifiedToo(true)]
    );
    assert_eq!(on(&mut test, texts::UNVERIFIED_TOO), Some(true));
    test.press(texts::UNVERIFIED_TOO);
    test.press(texts::DARK);
    assert_eq!(on(&mut test, texts::DARK), Some(true));

    test.screen.warn_unverified();
    assert_eq!(test.press(texts::CANCEL), [Action::CloseWarning]);
    assert_eq!(on(&mut test, texts::UNVERIFIED_TOO), Some(false));
    test.screen.warn_unverified();
    assert_eq!(
        test.press(texts::OPEN_ANYWAY),
        [Action::SetUnverifiedToo(true)]
    );
    assert_eq!(on(&mut test, texts::UNVERIFIED_TOO), Some(true));
}

#[test]
fn the_form_of_the_report_is_the_one_chosen() {
    use abfs_app::report::Form;
    assert_eq!(Form::from(abfs_ui::Form::Default), Form::Default);
    assert_eq!(Form::from(abfs_ui::Form::Full), Form::Full);
}
