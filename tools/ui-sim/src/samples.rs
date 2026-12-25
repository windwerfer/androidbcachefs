// SPDX-License-Identifier: GPL-2.0-only
//! Made-up states of the app, for the tests and the pictures.

use abfs_ui::{Disk, Entry, Failure, Line, List, PAGE, Rescue, Shown, Weight, texts};

const UUID: &str = "8a3c1e52-6b0d-4c3f-9f1e-0123456789ab";
const DEVICE: &str = "usb:/dev/bus/usb/001/002";

fn line(weight: Weight, text: &str) -> Line {
    Line {
        weight,
        text: text.into(),
    }
}

/// An open disk of which nothing bad is known.
pub fn disk(name: &str) -> Disk {
    Disk {
        key: (name.into(), None),
        name: name.into(),
        place: texts::place(UUID, DEVICE),
        access: texts::OPEN.into(),
        lines: vec![line(Weight::Plain, texts::NO_DAMAGE_RECORDED)],
        counts: Vec::new(),
        root: Some(UUID.into()),
        list: None,
        rescue: None,
    }
}

fn with(name: &str, lines: &[(Weight, &str)]) -> Disk {
    let lines = lines.iter().map(|(weight, text)| line(*weight, text));
    Disk {
        lines: lines.collect(),
        ..disk(name)
    }
}

fn refused(name: &str, access: &str, lines: &[(Weight, &str)]) -> Disk {
    Disk {
        access: access.into(),
        root: None,
        ..with(name, lines)
    }
}

/// A disk with damage, and a list.
pub fn damaged(name: &str) -> Disk {
    let found = texts::copy_first(texts::DAMAGE_FOUND);
    Disk {
        counts: vec![
            texts::count(3, false, texts::DAMAGED),
            texts::count(30_000, true, texts::UNVERIFIED),
            texts::count(1, false, texts::FOLDERS),
        ],
        list: Some(7),
        ..with(name, &[(Weight::Damage, found.as_str())])
    }
}

/// A damaged disk that can have the rescue, the one with the number @open; @on as [`Rescue::on`].
pub fn rescuable(name: &str, open: u64, on: Option<bool>) -> Disk {
    Disk {
        rescue: Some(Rescue {
            open,
            root: format!("{name}:zeroes"),
            on,
        }),
        ..damaged(name)
    }
}

fn shown(disks: Vec<Disk>) -> Shown {
    Shown {
        disks,
        versions: vec![
            "App: library 0.1.0, debug build of commit 0123456789ab".into(),
            "Engine: bcachefs-tools 0123456789abcdef0123456789abcdef01234567 with this app's patches"
                .into(),
            "Android: 16, API 36".into(),
            "Device: Somebody A tablet".into(),
        ],
        ..Shown::default()
    }
}

/// Every state of the first screen, by name.
pub fn states() -> Vec<(&'static str, Shown)> {
    use Weight::{Attention, Damage, Plain};
    let one = |disk| shown(vec![disk]);
    let recorded = texts::copy_first(texts::DAMAGE_RECORDED);
    let failed = |why: &str| Shown {
        idle: true,
        failure: Some(Failure {
            why: why.into(),
            device: DEVICE.into(),
        }),
        ..shown(Vec::new())
    };
    vec![
        (
            "no-disk",
            Shown {
                idle: true,
                ..shown(Vec::new())
            },
        ),
        (
            "opening",
            Shown {
                opening: vec![DEVICE.into()],
                ..shown(Vec::new())
            },
        ),
        ("open", one(disk("Holiday photos"))),
        (
            "settings-not-saved",
            Shown {
                unsaved: true,
                ..one(disk("Holiday photos"))
            },
        ),
        (
            "check-due",
            one(with(
                "Backup",
                &[
                    (Attention, texts::CHECK_DUE),
                    (Attention, texts::NOT_REMOVED_SAFELY),
                ],
            )),
        ),
        ("unread", one(with("Backup", &[(Attention, texts::UNREAD)]))),
        (
            "damage-recorded",
            one(with("Backup", &[(Damage, recorded.as_str())])),
        ),
        ("damage-found", one(damaged("Backup"))),
        ("rescue-offered", one(rescuable("Backup", 1, None))),
        ("rescue-on", one(rescuable("Backup", 1, Some(false)))),
        ("rescue-of-all", one(rescuable("Backup", 1, Some(true)))),
        (
            "encrypted",
            one(refused(
                "Private",
                texts::LOCKED,
                &[(Plain, texts::NO_DAMAGE_RECORDED)],
            )),
        ),
        (
            "gone",
            one(refused(
                "Backup",
                &texts::gone("reading block 1234: EIO"),
                &[],
            )),
        ),
        (
            "earlier-state",
            Shown {
                idle: true,
                ..one(refused(
                    "Backup",
                    texts::SUPERSEDED,
                    &[(Damage, texts::DAMAGE_THEN)],
                ))
            },
        ),
        (
            "cannot-be-opened",
            Shown {
                idle: true,
                ..one(refused(
                    "Backup",
                    &texts::cannot_be_opened("reading the superblock: wrong checksum"),
                    &[(Damage, texts::DAMAGE_FOUND)],
                ))
            },
        ),
        (
            "not-bcachefs",
            failed("This disk looks like it has NTFS. This app reads only bcachefs."),
        ),
        (
            "stopped",
            Shown {
                stopped: Some(
                    "The engine stopped after an internal error. Start the app again.".into(),
                ),
                ..one(refused(
                    "Holiday photos",
                    texts::STOPPED,
                    &[(Plain, texts::NO_DAMAGE_RECORDED)],
                ))
            },
        ),
    ]
}

/// More disks than a screen has room for, some with names made to break a layout.
pub fn many() -> Shown {
    let mut disks: Vec<Disk> = (0..30).map(|i| damaged(&format!("Disk {i}"))).collect();
    disks.push(damaged(&"W".repeat(400)));
    disks.push(rescuable(&"V".repeat(400), 7, Some(false)));
    disks.push(damaged(&"\u{fffd}".repeat(32)));
    disks.push(damaged(&"a\u{301}\u{fe0f}\u{200d}".repeat(50)));
    disks.push(damaged(" "));
    disks.push(damaged(""));
    shown(disks)
}

/// The page from @first on of a list of @total files, for @shown.
pub fn with_list(shown: Shown, first: usize, total: usize) -> Shown {
    let entry = |i: usize| Entry {
        name: match i % 5 {
            0 => format!("{}.jpg", "long-name-without-a-space".repeat(9)),
            _ => format!("photo {i}.jpg"),
        },
        folder: (i % 7 != 6).then(|| texts::in_folder("/Pictures/2026/Somewhere far away")),
        wrong: match i % 3 {
            0 => line(
                Weight::Damage,
                &texts::missing(texts::IS_DAMAGED, 4096, false),
            ),
            1 if i.is_multiple_of(2) => line(Weight::Attention, texts::IS_UNCHECKED),
            1 => line(Weight::Attention, texts::IS_UNVERIFIED),
            _ => line(Weight::Attention, texts::IS_NOT_READ),
        },
    };
    Shown {
        list: Some(List {
            of: "Backup".into(),
            place: texts::place(UUID, DEVICE),
            access: texts::OPEN.into(),
            more: true,
            counts: damaged("").counts,
            total,
            first,
            entries: (first..total).take(PAGE).map(entry).collect(),
        }),
        ..shown
    }
}

/// A report with lines made to break a layout, and as many of a log as fit in @bytes. No line is there
/// twice, but the empty ones.
pub fn report(bytes: usize) -> String {
    let mut text = format!(
        "androidbcachefs: report\n\nDisks\n{} ({UUID}) on {DEVICE}: open, read-only\n{}\n{}\n\nLog\n",
        "W".repeat(1000),
        "\u{fffd}".repeat(300),
        "a\u{301}\u{fe0f}\u{200d}".repeat(150),
    );
    for i in 0.. {
        let line = format!("2026-12-25T10:00:00.000Z W message {i}\n");
        if text.len() + line.len() > bytes {
            break;
        }
        text += &line;
    }
    text
}
