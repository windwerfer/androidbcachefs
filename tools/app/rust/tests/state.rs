// SPDX-License-Identifier: GPL-2.0-only
//! The state of a disk as the app's snapshot and its screen's text have it (plan-goal6 S1), on images
//! that are in each: the smoke image; the same asking for a recovery pass, and with the option
//! `errors=panic`; one only formatted; one not shut down; the encrypted one,
//! locked; one whose file data arrives damaged; one that fails a read and is then gone; and one that
//! is shorter than its superblock says and is refused. And that the snapshot is there while a disk is being opened.
//! Ignored unless run with `--ignored`, as it needs the images: scripts/host-smoke.sh makes them and
//! runs this with `ABFS_APP_IMAGES` set to their directory.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use abfs_app::api;
use abfs_app::error::Kind;
use abfs_app::notices::{Id, Notice};
use abfs_app::state::{Access, Disk, DiskState, Failure};
use abfs_block_source::FileSource;
use abfs_fs_read::NamedSource;
use abfs_ui::texts;
use bcachefs_kernel::os::block_source::{BlockSource, IoCause, SourceError, check_range};

mod acting;
mod disks;

use acting::{Act, Acting, Rule, every, find};
use disks::{images, named};

const UNSAFELY: &str = "This stick was not removed safely.";

fn acting(image: &str) -> (NamedSource, Arc<Mutex<Rule>>) {
    let rule = Arc::new(Mutex::new(every(Act::Pass)));
    let source = Acting {
        image: FileSource::open(&images().join(image)).unwrap(),
        rule: Arc::clone(&rule),
    };
    (named(Arc::new(source)), rule)
}

/// The one disk of the snapshot.
fn disk() -> Disk {
    let mut disks = api::snapshot().disks;
    assert_eq!(disks.len(), 1, "{disks:?}");
    disks.remove(0)
}

/// The image @image opened and its root listed: its access, its state, the note, and @text is in the
/// screen's.
fn check(image: &str, access: Access, state: DiskState, not_removed_safely: bool, text: &str) {
    let (dev, _) = acting(image);
    let root = api::open_source(dev, "state".into()).unwrap_or_else(|e| panic!("{image}: {e}"));
    api::children(format!("{root}:1:4096"), None).unwrap_or_else(|e| panic!("{image}: {e}"));
    let disk = disk();
    assert_eq!(disk.root_id, root, "{image}");
    assert_eq!((disk.access, disk.state), (access, state), "{image}");
    assert_eq!(disk.not_removed_safely, not_removed_safely, "{image}");
    let shown = api::status();
    assert!(shown.contains(text), "{image}: {shown}");
    assert_eq!(
        shown.contains(UNSAFELY),
        not_removed_safely,
        "{image}: {shown}"
    );
    api::close(root).unwrap();
    assert_eq!(api::snapshot().disks, [], "{image}: closed");
    println!("state: {image}: ok: {state:?}, not removed safely: {not_removed_safely}");
}

/// The smoke image opened, and @handle of a large file of it.
fn open_large() -> (String, u64, Arc<Mutex<Rule>>) {
    let (dev, rule) = acting("smoke/smoke.img");
    let root = api::open_source(dev, "state".into()).unwrap_or_else(|e| panic!("{e}"));
    let handle = api::open(find(&root, "large-5m.bin"), "r").unwrap().handle;
    assert_eq!(disk().state, DiskState::NoDamageRecorded);
    (root, handle, rule)
}

/// The state changes with the read that meets something, and damage stays when the stick goes.
fn check_reads() {
    let (root, handle, rule) = open_large();
    *rule.lock().unwrap() = every(Act::Fail(SourceError::Io(IoCause::Os(5))));
    api::read(handle, 0, 4096).expect_err("a failed read");
    assert_eq!(disk().state, DiskState::Unread, "a cable is no damage");
    assert!(!api::status().contains("Damage"), "{}", api::status());
    *rule.lock().unwrap() = every(Act::Fail(SourceError::Gone));
    let e = api::read(handle, 0, 4096).expect_err("gone");
    assert_eq!(e.kind, Kind::Gone, "{e}");
    let gone = disk();
    assert!(matches!(gone.access, Access::Gone(_)), "{gone:?}");
    assert!(!gone.state.is_damage(), "{gone:?}");
    assert!(!api::status().contains("Damage"), "{}", api::status());
    api::close(root).unwrap();
    println!("state: gone: ok");

    let (root, handle, rule) = open_large();
    *rule.lock().unwrap() = every(Act::Flip);
    let e = api::read(handle, 0, 4096).expect_err("damaged data");
    assert_eq!(e.kind, Kind::Damaged, "{e}");
    assert_eq!(disk().state, DiskState::DamageFound);
    let shown = api::status();
    assert!(shown.contains("Damage found while reading"), "{shown}");
    *rule.lock().unwrap() = every(Act::Fail(SourceError::Gone));
    api::read(handle, 1 << 20, 4096).expect_err("gone");
    let gone = disk();
    assert!(matches!(gone.access, Access::Gone(_)), "{gone:?}");
    assert_eq!(gone.state, DiskState::DamageFound, "damage stays known");
    api::close(root).unwrap();
    println!("state: damaged data: ok");
}

/// The first half of an image, which keeps the snapshot of its first read.
struct Watching {
    image: FileSource,
    seen: Arc<Mutex<Option<abfs_app::state::Snapshot>>>,
}

impl BlockSource for Watching {
    fn size(&self) -> u64 {
        self.image.size() / 2
    }

    fn logical_block_size(&self) -> u32 {
        self.image.logical_block_size()
    }

    fn read_at(&self, offset: u64, buf: &mut [u8]) -> Result<(), SourceError> {
        let mut seen = self.seen.lock().unwrap();
        seen.get_or_insert_with(api::snapshot);
        check_range(self.size(), offset, buf.len())?;
        self.image.read_at(offset, buf)
    }
}

/// The unclean image cut in half: refused after its superblock was read, with what the disk says of
/// itself; and while it was being opened the snapshot said so, without waiting for the end.
fn check_refused() {
    let seen = Arc::new(Mutex::new(None));
    let source = Watching {
        image: FileSource::open(&images().join("unclean/unclean.img")).unwrap(),
        seen: Arc::clone(&seen),
    };
    let e = api::open_source(named(Arc::new(source)), "refused".into())
        .expect_err("a device smaller than its filesystem");
    let opening = seen.lock().unwrap().take().expect("a read");
    assert_eq!(opening.opening, ["refused"]);
    assert!(opening.text().contains("Opening refused ..."));

    let after = api::snapshot();
    assert!(
        after.opening.is_empty() && after.disks.is_empty(),
        "{after:?}"
    );
    let Some(Failure::Disk(disk)) = &after.failure else {
        panic!("{after:?}");
    };
    assert_eq!(disk.access, Access::CannotOpen(e.unnamed().to_string()));
    assert_eq!(
        (disk.state, disk.not_removed_safely),
        (DiskState::NoDamageRecorded, true)
    );
    // After the lines of the disks closed before.
    let shown = api::status();
    let (_, shown) = shown.rsplit_once("cannot be opened: ").expect("refused");
    // The files refused before are told below it.
    let shown = shown.replace(texts::REFUSED_NOT_WHOLE, "");
    assert!(!shown.contains("amage"), "{shown}");
    println!("state: refused: ok: {e}");
}

/// The notification of the smoke image, from its open to its close.
fn check_notices() {
    let due = || -> Vec<Notice> {
        let next = || api::wait_for_notice(Some(Duration::ZERO));
        std::iter::from_fn(next).collect()
    };
    assert!(due().is_empty(), "no disk is open");
    let image = images().join("smoke/smoke.img");
    let size = std::fs::metadata(&image).unwrap().len();
    let (dev, _) = acting("smoke/smoke.img");
    let root = api::open_source(dev, "state".into()).unwrap();
    let opened = due();
    let [Notice { id, note }] = &opened[..] else {
        panic!("{opened:?}");
    };
    assert_eq!(*id, Id::Disks);
    let note = note.as_ref().expect("shown");
    assert_eq!(note.title, disk().title);
    let text = format!("bcachefs, {}, open, read-only", texts::size(size));
    assert_eq!(note.text, text);
    assert_eq!(note.buttons, [("Open".to_string(), root.clone())]);
    api::children(format!("{root}:1:4096"), None).unwrap();
    assert!(due().is_empty(), "nothing new");
    api::front(true);
    assert_eq!(due(), opened, "the app came to the front");
    api::front(false);
    api::close(root).unwrap();
    let note = None;
    assert_eq!(due(), [Notice { id: *id, note }]);
    println!("state: notices: ok: {text}");
}

#[test]
#[ignore = "needs the images of scripts/make-test-image.sh; scripts/host-smoke.sh runs it"]
fn each_disk_has_its_state() {
    use DiskState::{CheckDue, NoDamageRecorded};
    let nothing = "No damage recorded. The app does not check the whole disk.";
    check(
        "smoke/smoke.img",
        Access::Open,
        NoDamageRecorded,
        false,
        nothing,
    );
    check(
        "state/check-due.img",
        Access::Open,
        CheckDue,
        false,
        "A check is due.",
    );
    check(
        "state/errors-panic.img",
        Access::Open,
        NoDamageRecorded,
        false,
        nothing,
    );
    check(
        "state/only-formatted.img",
        Access::Open,
        NoDamageRecorded,
        false,
        nothing,
    );
    check(
        "unclean/unclean.img",
        Access::Open,
        NoDamageRecorded,
        true,
        nothing,
    );
    check(
        "encrypted/encrypted.img",
        Access::Locked,
        NoDamageRecorded,
        false,
        nothing,
    );
    // First, as the app keeps what the others find on the same image.
    check_notices();
    check_reads();
    check_refused();
    println!("state: passed");
}
