// SPDX-License-Identifier: GPL-2.0-only
//! Every text the app itself writes on its screens, English only, so that other languages have one
//! place to follow. Not here: why something failed, which comes with the error, and the words
//! inside a report. No text says that a disk is sound, as the app does not check it whole.

pub const APP: &str = "androidbcachefs";

pub const NO_DISK: &str = "No bcachefs disk is open. Plug in a USB disk and allow access.";
pub const LAST_FAILURE: &str = "Last failure";

pub fn opening(device: &str) -> String {
    format!("Opening {device} ...")
}

/// What is known of a disk's damage.
pub const NO_DAMAGE_RECORDED: &str = "No damage recorded. The app does not check the whole disk.";
pub const CHECK_DUE: &str = "A check is due. Run a check on a Linux computer.";
pub const UNREAD: &str =
    "Something could not be read: the cable, the connection or a bad place on the disk.";
pub const DAMAGE_RECORDED: &str = "Damage recorded on the disk.";
pub const DAMAGE_FOUND: &str = "Damage found while reading.";
/// The owner's words (decision of 2026-12-25).
pub const COPY_FIRST: &str = "Copy your files to another disk before you try to repair this one.";
/// Of an earlier state of a disk: what to do about damage is said of the disk as it is now.
pub const DAMAGE_THEN: &str = "It was known to be damaged then.";
/// A note beside any state, no error, in the owner's words (decision of 2026-12-23).
pub const NOT_REMOVED_SAFELY: &str = "This stick was not removed safely.";

/// @damage of a disk whose files may still be copied, with that advice.
pub fn copy_first(damage: &str) -> String {
    format!("{damage} {COPY_FIRST}")
}

/// Whether a disk's files can be reached.
pub const OPEN: &str = "open, read-only";
/// Of an open disk once the engine stopped.
pub const STOPPED: &str = "cannot be read until the app starts again";
pub const LOCKED: &str = "locked: encrypted, this version takes no key";
pub const CLOSED: &str = "closed";
pub const SUPERSEDED: &str = "an earlier state of this disk, it was written to since";

pub fn gone(why: &str) -> String {
    format!("gone: {why}")
}

pub fn cannot_be_opened(why: &str) -> String {
    format!("cannot be opened: {why}")
}

/// Where the disk @id is.
pub fn place(id: &str, device: &str) -> String {
    format!("{id} on {device}")
}

/// What is counted, for one and for many.
pub type Counted = (&'static str, &'static str);
pub const DAMAGED: Counted = ("file damaged", "files damaged");
pub const UNVERIFIED: Counted = ("file cannot be verified", "files cannot be verified");
pub const NOT_READ: Counted = ("file not completely read", "files not completely read");
pub const FOLDERS: Counted = ("folder may miss entries", "folders may miss entries");

/// @number of @of; @more: there were others, not counted.
pub fn count(number: u64, more: bool, of: Counted) -> String {
    let least = if more { "at least " } else { "" };
    let of = if number == 1 { of.0 } else { of.1 };
    format!("{least}{number} {of}")
}

pub const SO_FAR: &str = "So far";

pub fn so_far(counts: &[String]) -> String {
    format!("{SO_FAR}: {}.", counts.join(", "))
}

/// Before the device in the line under a disk's name, in the side menu of Android's Files app and in
/// other apps: what is known of its damage, that in the data of files among it.
pub const ROOT_DAMAGED: &str = "Damaged";
pub const ROOT_UNREAD: &str = "Not everything could be read";

/// Above the entries of every folder there, of a disk whose index is damaged or could not be read whole.
pub const DISK_DAMAGED: &str =
    "This disk is damaged. Some files or folders may be missing or wrong.";
pub const DISK_UNREAD: &str =
    "Part of this disk could not be read. Some files or folders may be missing or wrong.";

/// Before that, above the entries of a folder of which some are left out: how many, or None if nobody
/// knows; for @damage, or else because they could not be read.
pub fn left_out(entries: Option<u64>, damage: bool) -> String {
    let (left_out, unread) = match entries {
        Some(1) => ("1 entry of this folder is not shown".to_string(), "it"),
        Some(n) => (format!("{n} entries of this folder are not shown"), "they"),
        None => (
            "Entries of this folder may be missing".to_string(),
            "a part of it",
        ),
    };
    if damage {
        format!("{left_out} because of damage.")
    } else {
        format!("{left_out}: {unread} could not be read.")
    }
}

/// The rescue place of the disk @name in other apps, beside the disk itself.
pub fn rescue_of(name: &str) -> String {
    format!("Rescue: {name}")
}

/// Before the device in the line under that name.
pub const ROOT_RESCUE: &str = "Damaged files, gaps filled with zeroes";
/// Above the entries of its folders, the first one unless it shows all files.
pub const RESCUE_ONLY: &str = "Only files known to be damaged or not verified are shown here.";
pub const RESCUE_CHECK: &str = "Parts of a file named incomplete may be missing, replaced by zeroes or old: \
    check each file.";
/// After them, if the device or the time did not allow it: such a file is called incomplete.
pub const RESCUE_NOT_ALL: &str = "Not all files could be checked in time.";

/// The button to the rescue of a disk's damaged files.
pub const RESCUE: &str = "Rescue damaged files";
/// The warning before it, under [`rescue_of`] the disk's name.
pub const RESCUE_IS: &str = "You get what can still be read. Parts of a file may be missing, old or replaced by \
    zeroes: check each file. The files on the disk stay as they are. The rescue ends when the disk is closed or \
    unplugged.";
/// In its place if the disk went meanwhile.
pub const RESCUE_GONE: &str = "The disk is gone or can no longer be read, so nothing can be rescued from it now. \
    Plug it in again to try once more.";
pub const SHOW_RESCUED: &str = "Show rescued files";
pub const ALL_FILES: &str = "Show all files";
pub const END_RESCUE: &str = "End the rescue";

/// Beside the disk @name while its rescue is on: where the files are, also if no app opened them; and
/// unless @all are shown, which.
pub fn rescue_is_on(name: &str, all: bool) -> String {
    let of = rescue_of(name);
    let on = format!("The rescue is on: in the Files app, choose \"{of}\" in the side menu.");
    if all {
        on
    } else {
        format!("{on} It has the files known to be damaged or not verified.")
    }
}

/// The disk @name where another one has the same name.
pub fn with_place(name: &str, place: &str) -> String {
    format!("{name} ({place})")
}

/// The button that @does something with the disk @name, where there are several.
pub fn of_disk(does: &str, name: &str) -> String {
    format!("{does}: {name}")
}

pub const OPEN_FILES: &str = "Open in the file browser";
pub const SHOW_LIST: &str = "Show these files and folders";

pub const LIST: &str = "Files and folders";
pub const LIST_IS: &str = "What was found damaged, not verified or not completely read. What no app asked for is not in it.";
pub const LIST_FULL: &str = "Some are missing here: there were more than this list can hold.";
pub const LIST_GONE: &str = "This list is no longer kept.";
pub const LIST_EMPTY: &str = "Nothing so far.";
pub const NAME_NOT_KNOWN: &str = "Name not known";
pub const EARLIER: &str = "Earlier entries";
pub const LATER: &str = "More entries";

pub fn part_of(first: usize, last: usize, total: usize) -> String {
    format!("{first} to {last} of {total}")
}

pub fn in_folder(folder: &str) -> String {
    format!("in {folder}")
}

/// Of a folder whose way from the root is not known whole.
pub fn below_unknown(folder: &str) -> String {
    format!("in {folder}, what is above it is not known")
}

pub fn unnamed(kind: &str, inode: u64) -> String {
    format!("{NAME_NOT_KNOWN} ({kind}, inode {inode})")
}

pub const FILE: &str = "file";
pub const FOLDER: &str = "folder";

/// What is wrong with one file or folder.
pub const IS_DAMAGED: &str = "damaged";
pub const IS_UNVERIFIED: &str = "cannot be verified";
/// Of a file that the setting [`UNVERIFIED_TOO`] does not open.
pub const IS_UNCHECKED: &str = "cannot be verified, parts may be missing: it does not open";
pub const IS_NOT_READ: &str = "not completely read";
pub const MAY_MISS_ENTRIES: &str = "may miss entries";

/// Of a file that was rescued; @more: at least so many bytes, so with none nothing is known of them.
pub fn missing(what: &str, bytes: u64, more: bool) -> String {
    let least = if more { "at least " } else { "" };
    match bytes {
        0 if more => format!("{what}, copied: how much of it is missing cannot be told"),
        0 => format!("{what}, no missing part was found"),
        1 => format!("{what}, {least}1 byte missing"),
        _ => format!("{what}, {least}{bytes} bytes missing"),
    }
}

/// If no app opens the disk @name.
pub fn open_yourself(name: &str) -> String {
    format!("Open the Files app and choose {name} in its side menu.")
}

/// If no app is there for a report.
pub const NOT_SHARED: &str = "No app took the report.";

pub const NOT_SAVED: &str = "The settings could not be saved. They last until the app ends; look at them again \
    after that.";

/// On the first screen once the user has closed a warning about files that cannot be verified, and the
/// button to that warning.
pub const REFUSED: &str = "A file that cannot be verified was not opened, or not read to its end.";
/// The same of a file that is damaged or could not be read.
pub const REFUSED_NOT_WHOLE: &str =
    "A file that is damaged or could not be read was not opened, or not read to its end.";
pub const ABOUT_REFUSED: &str = "What this means";

/// After why a file was refused, if this app has a warning about it, for the app that asked for it. The name is the one under
/// the app's icon (`app_name` in its strings.xml).
pub const APP_TELLS_MORE: &str = "The app \"bcachefs reader\" tells more.";
/// After why a file that is open already is not read on, if files like it may open or could be allowed to.
pub const OPEN_AGAIN: &str =
    "Files that cannot be verified have to be allowed before they are opened: open it again.";

/// The notifications, which other people may see on a locked device: no names of files. First how Android's settings
/// call the two kinds.
pub const NOTICE_DISKS: &str = "Connected disks";
pub const NOTICE_REFUSED: &str = "Files that did not open";

/// Of a disk: its file system, its size and whether its files can be reached.
pub fn basics(bytes: u64, access: &str) -> String {
    format!("bcachefs, {}, {access}", size(bytes))
}

/// @bytes as Android and the makers of disks count them.
pub fn size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["kB", "MB", "GB", "TB", "PB"];
    let (mut tenths, mut unit) = (bytes / 100, 0);
    while tenths >= 10_000 && unit + 1 < UNITS.len() {
        tenths /= 1000;
        unit += 1;
    }
    format!("{}.{} {}", tenths / 10, tenths % 10, UNITS[unit])
}

/// Over several disks, @number of them.
pub fn disks(number: usize) -> String {
    format!("{number} disks")
}

/// One of them, with what is said of it.
pub fn one_of_disks(name: &str, is: &str) -> String {
    format!("{name}: {is}")
}

/// The button that opens the disk in the file browser.
pub const NOTICE_OPEN: &str = "Open";

/// Of a refused file, for each kind of warning a name and what it is; a tap opens this app with the warning.
pub const NOTICE_UNVERIFIED: &str = "A file cannot be verified";
pub const NOTICE_UNVERIFIED_IS: &str =
    "It was not opened, or not read to its end. Tap to see why, and how to open such files.";
pub const NOTICE_UNCHECKED_IS: &str = "It was not opened, or not read to its end. Tap to see why.";
pub const NOTICE_NOT_WHOLE: &str = "A file is damaged or could not be read";
pub const NOTICE_NOT_WHOLE_IS: &str = "It was not opened, or not read to its end. If an app kept a part of it, do not use that copy. Tap for more.";

pub const SETTINGS: &str = "Settings";
pub const BACK: &str = "Back";

pub const FILES: &str = "Files";
pub const UNVERIFIED_TOO: &str = "Open unverified files too";
/// It names the kinds of place in the disk's index that may be damaged, and no number: none is
/// known for a user's disk.
pub const ABOUT_UNVERIFIED_TOO: &str = "Files that cannot be verified: a damaged place in the disk's index \
    leads to them, where it keeps names and folders, sizes and dates, or where the data is. Most of these \
    files are probably fine, a few may be wrong. Files known to be damaged still do not open.";

pub const APPEARANCE: &str = "Appearance";
pub const AS_THE_SYSTEM: &str = "As the system";
pub const LIGHT: &str = "Light";
pub const DARK: &str = "Dark";

pub const REPORT: &str = "Report";
pub const ABOUT_REPORT: &str = "A text about the app, the system, your disks and what the app did, for whoever \
    helps you. You choose the app it goes to.";
pub const REPORT_DEFAULT: &str = "Without the engine's messages";
pub const ABOUT_DEFAULT: &str = "It can hold the names and UUIDs of your disks, but no names of files and \
    nothing of what is in them.";
pub const REPORT_FULL: &str = "Full, with the engine's messages";
pub const ABOUT_FULL: &str = "Warning: it can hold the names of your files and folders and small pieces of \
    what is in them. Read it before you give it to anybody.";
pub const READ: &str = "Read the report";
pub const SHARE: &str = "Share the report";

pub const ABOUT: &str = "About";
pub const ONLY_READS: &str = "This app only reads. It never writes to your disk.";
pub const LICENCE: &str = "This app is free software under the GNU General Public License, version 2 only \
    (GPL-2.0-only).";
pub const PARTS: &str = "It contains:";
/// The parts and their licences; docs/licences.md has each one.
pub const LICENCES: [&str; 6] = [
    "bcachefs-tools, the engine: GPL-2.0-only",
    "liburcu: LGPL-2.1-or-later",
    "lz4: BSD-2-Clause",
    "zstd: BSD-3-Clause or GPL-2.0-only",
    "egui, which draws this screen: MIT or Apache-2.0, used under MIT",
    "other Rust libraries: MIT, Zlib, Unicode-3.0, GPL-2.0-only, or Apache-2.0 with the LLVM exception",
];

/// The warning, as the owner approved it (docs/agents/decisions.md, 2026-12-24).
pub const WARNING: &str = "This file could not be fully verified.";
pub const WARNING_IS: &str = "Part of the disk's index is damaged, so bcachefs can't confirm that this file is \
    right. It is probably fine, but it may be wrong or out of date. Many file systems, NTFS for example, \
    don't check file contents and would usually open it without telling you.";
pub const OPEN_ANYWAY: &str = "Open such files anyway";
pub const CANCEL: &str = "Cancel";

/// After [`WARNING`], of a file that does not open with the setting either, so with [`CLOSE`]
/// alone.
pub const UNCHECKED_IS: &str = "Part of the disk's index is damaged or could not be read. Parts of this file may be \
    missing, and bcachefs can't tell whether they are. That is why it does not open, even if files that can't be \
    verified are allowed.";
pub const CLOSE: &str = "Close";
/// In place of [`UNCHECKED_IS`] if the file's disk can have the rescue: its button is below.
pub const UNCHECKED_RESCUE: &str = "Part of the disk's index is damaged or could not be read. Parts of this file may \
    be missing, and bcachefs can't tell whether they are. You may still get a part of it.";

/// The warning about a file that is damaged or could not be read, with [`CLOSE`].
pub const NOT_WHOLE: &str = "This file is damaged or could not be read.";
pub const NOT_WHOLE_IS: &str = "The app that opened it got an error. It may have kept a part of the file: do not \
    use that copy.";
/// The same if its disk can have the rescue.
pub const NOT_WHOLE_RESCUE: &str = "The app that opened it got an error. It may have kept a part of the file: do \
    not use that copy. You may still get a part of it.";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_missing_is_said_with_at_least_if_there_may_be_more() {
        for (bytes, more, is) in [
            (0, false, "damaged, no missing part was found"),
            (
                0,
                true,
                "damaged, copied: how much of it is missing cannot be told",
            ),
            (1, false, "damaged, 1 byte missing"),
            (1, true, "damaged, at least 1 byte missing"),
            (512, false, "damaged, 512 bytes missing"),
            (512, true, "damaged, at least 512 bytes missing"),
        ] {
            assert_eq!(missing(IS_DAMAGED, bytes, more), is);
        }
    }

    #[test]
    fn a_size_has_one_decimal_and_the_largest_unit_that_fits() {
        for (bytes, is) in [
            (0, "0.0 kB"),
            (999, "0.9 kB"),
            (999_999, "999.9 kB"),
            (1_000_000, "1.0 MB"),
            (15_376_318_464, "15.3 GB"),
            (2_000_398_934_016, "2.0 TB"),
            (u64::MAX, "18446.7 PB"),
        ] {
            assert_eq!(size(bytes), is, "{bytes}");
        }
    }

    #[test]
    fn what_a_folder_left_out_is_called_damage_only_if_it_is() {
        for (entries, damage, want) in [
            (
                Some(1),
                true,
                "1 entry of this folder is not shown because of damage.",
            ),
            (
                Some(2),
                true,
                "2 entries of this folder are not shown because of damage.",
            ),
            (
                None,
                true,
                "Entries of this folder may be missing because of damage.",
            ),
            (
                Some(1),
                false,
                "1 entry of this folder is not shown: it could not be read.",
            ),
            (
                Some(2),
                false,
                "2 entries of this folder are not shown: they could not be read.",
            ),
            (
                None,
                false,
                "Entries of this folder may be missing: a part of it could not be read.",
            ),
        ] {
            assert_eq!(left_out(entries, damage), want);
        }
    }
}
