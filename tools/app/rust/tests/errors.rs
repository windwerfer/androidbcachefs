// SPDX-License-Identifier: GPL-2.0-only
//! Why a read failed, as the app's logic is told it (plan-damage D3): a source that serves an image
//! and, once told, changes or fails the reads that follow, and a USB stick in software. Wrong bytes
//! are `Damaged`, plain and compressed, with a checksum and without one, but only if they are wrong again
//! when read again; a bad sector is told from a device that is gone, and that from any other failure; and
//! where several come together damage wins, while a device that is gone is never called damage. The same
//! for an open that is refused and for a folder that cannot be listed. Each file and folder that failed is
//! once in its disk's list (plan-damage D4), also after the stick is gone and closed. In every case what is given out with success is
//! what the tree has. Ignored unless run with `--ignored`, as it needs the images:
//! scripts/host-smoke.sh makes them and runs this with `ABFS_APP_IMAGES` set to their directory.

use std::fs;
use std::sync::{Arc, Mutex};

use abfs_app::api;
use abfs_app::error::{AppError, Kind};
use abfs_app::losses::{Listed, Losses, What};
use abfs_app::state::{Access, Disk, DiskState, Failure, Snapshot};
use abfs_block_source::FileSource;
use abfs_block_source::usb::disk::UsbDisk;
use abfs_fs_read::{Cause, DoubtKind, NamedSource, Origin, State};
use abfs_ui::texts;
use abfs_usb_sim::{Fault, MEDIUM_ERROR, UsbSim, When};
use bcachefs_kernel::os::block_source::{Aligned, IoCause, SourceError};

mod acting;
mod disks;

use acting::{Act, Acting, Rule, at, every, find};
use disks::{images, named};

/// A read the size a provider's proxy asks for, and one of many extents.
const PIECE: usize = 128 * 1024;
const LARGE: usize = 1 << 20;

/// The image KIND as a source, and what tells it what to do: @rule until told otherwise.
fn source(kind: &str, rule: Rule) -> (NamedSource, Arc<Mutex<Rule>>) {
    let rule = Arc::new(Mutex::new(rule));
    let source = Acting {
        image: FileSource::open(&images().join(kind).join(format!("{kind}.img"))).unwrap(),
        rule: Arc::clone(&rule),
    };
    (named(Arc::new(source)), rule)
}

/// A file of the image KIND, opened on a source that passes every read until told otherwise.
struct Case {
    root: String,
    handle: u64,
    want: Vec<u8>,
    rule: Arc<Mutex<Rule>>,
}

impl Case {
    fn open(kind: &str, path: &str) -> Case {
        let (dev, rule) = source(kind, every(Act::Pass));
        let root = api::open_source(dev, "errors".into()).unwrap_or_else(|e| panic!("{kind}: {e}"));
        let handle = api::open(find(&root, path), "r")
            .unwrap_or_else(|e| panic!("{kind}: {path}: {e}"))
            .handle;
        let want = fs::read(images().join(kind).join("tree").join(path)).unwrap();
        Case {
            root,
            handle,
            want,
            rule,
        }
    }

    fn set(&self, rule: Rule) {
        *self.rule.lock().unwrap() = rule;
    }

    /// Up to @len bytes at @at: those of the tree, or an error.
    fn read(&self, at: usize, len: usize) -> Result<usize, AppError> {
        let got = api::read(self.handle, at as u64, len)?;
        let want = &self.want[at..self.want.len().min(at + len)];
        assert!(got == want, "{len} bytes at {at}: wrong bytes with success");
        Ok(got.len())
    }

    /// The file read in pieces up to its end or an error.
    fn read_all(&self) -> Result<(), AppError> {
        let mut at = 0;
        while at < self.want.len() {
            at += self.read(at, PIECE)?;
        }
        Ok(())
    }

    /// How often the first bytes of the device were read since the last [`Self::set`]: only the app
    /// itself does, to learn whether it is gone.
    fn probes(&self) -> usize {
        let rule = self.rule.lock().unwrap();
        rule.reads.iter().filter(|at| **at == 0).count()
    }

    fn state(&self) -> State {
        api::damage(self.root.clone()).unwrap().state()
    }

    fn listed(&self) -> bool {
        !api::roots(None).unwrap().rows.is_empty()
    }

    fn close(self) {
        api::release(self.handle).unwrap();
        api::close(self.root).unwrap();
    }
}

fn medium() -> Act {
    Act::Fail(SourceError::Io(IoCause::Sense {
        key: MEDIUM_ERROR.key,
        asc: MEDIUM_ERROR.asc,
        ascq: MEDIUM_ERROR.ascq,
    }))
}

/// Each way a read of the file @path of the image @kind fails, and what is told of it.
fn check_causes(kind: &str, path: &str) {
    let gone = || Act::Fail(SourceError::Gone);
    let os = || Act::Fail(SourceError::Io(IoCause::Os(5)));
    let mixed = |first, rest| at(None, first, usize::MAX, rest);
    for (name, rule, is, cause, state) in [
        (
            "wrong bytes",
            every(Act::Flip),
            Kind::Damaged,
            Cause::Damaged,
            State::Damaged,
        ),
        (
            "a bad sector",
            every(medium()),
            Kind::Io,
            Cause::Medium,
            State::Unread,
        ),
        (
            "gone",
            every(gone()),
            Kind::Gone,
            Cause::Gone,
            State::Unread,
        ),
        (
            "no answer in time",
            every(Act::Fail(SourceError::Timeout)),
            Kind::Timeout,
            Cause::Other,
            State::Unread,
        ),
        (
            "an access refused",
            every(Act::Fail(SourceError::Refused)),
            Kind::Refused,
            Cause::Other,
            State::Unread,
        ),
        (
            "wrong bytes once, then gone",
            at(None, Act::Flip, 1, gone()),
            Kind::Gone,
            Cause::Gone,
            State::Unread,
        ),
        (
            "wrong bytes once, then no answer in time",
            at(None, Act::Flip, 1, Act::Fail(SourceError::Timeout)),
            Kind::Timeout,
            Cause::Other,
            State::Unread,
        ),
        (
            "an error that says no more",
            every(os()),
            Kind::Io,
            Cause::Other,
            State::Unread,
        ),
        (
            "a bad sector, and an error that says no more",
            mixed(medium(), os()),
            Kind::Io,
            Cause::Other,
            State::Unread,
        ),
        (
            "wrong bytes, then gone",
            mixed(Act::Flip, gone()),
            Kind::Damaged,
            Cause::Damaged,
            State::Damaged,
        ),
        (
            "wrong bytes, and a bad sector",
            mixed(Act::Flip, medium()),
            Kind::Damaged,
            Cause::Damaged,
            State::Damaged,
        ),
    ] {
        let case = Case::open(kind, path);
        assert_eq!(case.state(), State::NothingMet, "{kind}: {name}");
        case.set(rule);
        let e = case
            .read(0, LARGE)
            .expect_err("a read of what is wrong or cannot be read");
        assert_eq!((e.kind, e.cause), (is, cause), "{kind}: {name}: {e}");
        assert_eq!(case.state(), state, "{kind}: {name}: {e}");
        // Only an error that says no more is asked about.
        let probes = usize::from(is == Kind::Io);
        assert_eq!(case.probes(), probes, "{kind}: {name}: {e}");
        assert_eq!(case.listed(), is != Kind::Gone, "{kind}: {name}: {e}");
        println!("errors: {kind}: ok: {name}: {e}");
        if is != Kind::Gone {
            // The volume stays open, and what is read well is given out.
            case.set(every(Act::Pass));
            case.read_all().unwrap_or_else(|e| panic!("{name}: {e}"));
        }
        case.close();
    }
}

/// Data that arrives wrong @turns times and then right: the right bytes, and no damage found. The log
/// has it, but for plain data with a checksum that was wrong only once.
fn check_passing(kind: &str, path: &str, turns: usize) {
    let case = Case::open(kind, path);
    case.set(at(None, Act::Flip, turns, Act::Pass));
    let read = case.read(0, LARGE);
    read.unwrap_or_else(|e| panic!("{kind}: wrong {turns} times, then right: {e}"));
    let damage = api::damage(case.root.clone()).unwrap();
    assert_eq!(damage.state(), State::NothingMet, "{kind}: {damage:?}");
    let logged = kind != "smoke" || turns > 1;
    assert_eq!(damage.has(Origin::Passing), logged, "{kind}: {damage:?}");
    assert_eq!(case.rule.lock().unwrap().turns, 0, "{kind}: not read again");
    // Not the screen's text, which also has what earlier opens of this image met.
    let state = api::snapshot().disks[0].state;
    assert_eq!(state, DiskState::NoDamageRecorded, "{kind}");
    case.close();
    println!("errors: {kind}: ok: wrong {turns} times, then right: read, no damage");
}

/// The open and the listing of the root folder of the image @kind, with a fault at each place read in
/// them: wrong bytes for good, wrong once, and a failed read. Where the open is refused or the folder
/// does not list for wrong bytes, that is damage, on the screen too; for a failed read it never is.
fn check_open(kind: &str) {
    let list = |root: &str| api::children(format!("{root}:1:4096"), None).map(|_| ());
    let (dev, rule) = source(kind, every(Act::Pass));
    let root = api::open_source(dev, "errors".into()).unwrap();
    list(&root).unwrap();
    api::close(root).unwrap();
    let mut places = std::mem::take(&mut rule.lock().unwrap().reads);
    places.sort_unstable();
    places.dedup();
    let (mut refused, mut unlisted) = (0, 0);
    let mut try_with = |place, act: Act, turns| {
        let wrong = act == Act::Flip;
        let what = format!("{kind}: {act:?} at {place}, {turns} times");
        let (dev, _) = source(kind, at(Some(place), act, turns, Act::Pass));
        let (e, state) = match api::open_source(dev, "errors".into()) {
            Err(e) => {
                // One that could not even read its superblock says nothing of the disk.
                let Some(Failure::Disk(disk)) = api::snapshot().failure else {
                    panic!("{what}: {e}");
                };
                assert!(matches!(disk.access, Access::CannotOpen(_)), "{what}");
                // Without its list, which has what earlier opens of this image met.
                let alone = Snapshot {
                    failure: Some(Failure::Disk(Disk {
                        listed: None,
                        ..disk.clone()
                    })),
                    ..Snapshot::default()
                };
                let shown = alone.text();
                assert!(shown.contains("cannot be opened: "), "{what}: {shown}");
                let said = shown.contains("Damage found while reading");
                assert_eq!(said, wrong, "{what}: {shown}");
                refused += usize::from(wrong);
                (Some(e), disk.state)
            }
            Ok(root) => {
                let e = list(&root).err();
                let state = api::snapshot().disks[0].state;
                api::close(root).unwrap();
                unlisted += usize::from(wrong && e.is_some());
                (e, state)
            }
        };
        if wrong && turns == 1 {
            let refused = matches!(&e, Some(e) if e.msg.contains("opening "));
            assert!(!refused, "{what}: {e:?}");
        } else if wrong && let Some(e) = e {
            assert_eq!((e.kind, e.cause), (Kind::Damaged, Cause::Damaged), "{what}");
            assert_eq!(state, DiskState::DamageFound, "{what}: {e}");
        } else if !wrong {
            assert!(!state.is_damage(), "{what}: {state:?}");
            if let Some(e) = e {
                assert_ne!(e.kind, Kind::Damaged, "{what}");
                assert_eq!(state, DiskState::Unread, "{what}: {e}");
            }
        }
    };
    for place in places {
        try_with(place, Act::Flip, usize::MAX);
        try_with(place, Act::Flip, 1);
        try_with(
            place,
            Act::Fail(SourceError::Io(IoCause::Os(5))),
            usize::MAX,
        );
    }
    assert!(refused > 0 && unlisted > 0, "{refused} {unlisted}");
    println!("errors: {kind}: ok: {refused} opens refused, {unlisted} listings failed: damage");
}

/// Every read of the device fails from the first, second, ... of an open on: the failure says what the
/// device said, whether the superblock was read or not.
fn check_open_fails(kind: &str) {
    let (mut before, mut after) = (0, 0);
    for (act, is, cause) in [
        (medium(), Kind::Io, Cause::Medium),
        (Act::Fail(SourceError::Gone), Kind::Gone, Cause::Gone),
        (Act::Fail(SourceError::Timeout), Kind::Timeout, Cause::Other),
    ] {
        for n in 0.. {
            let mut rule = every(act.clone());
            rule.after = n;
            let (dev, _) = source(kind, rule);
            let e = match api::open_source(dev, "errors".into()) {
                Err(e) => e,
                Ok(root) => {
                    api::close(root).unwrap();
                    break;
                }
            };
            assert_eq!((e.kind, e.cause), (is, cause), "{kind}: read {n}: {e}");
            match api::snapshot().failure {
                Some(Failure::Disk(disk)) => {
                    assert_eq!(disk.state, DiskState::Unread, "{kind}: read {n}: {e}");
                    after += 1;
                }
                _ => before += 1,
            }
        }
    }
    assert!(before > 0 && after > 0, "{kind}: {before} {after}");
    println!("errors: {kind}: ok: failed opens: {before} with no superblock, {after} after it");
}

/// A folder of the image with many files, a node of it wrong: the entries in the others are listed, and a
/// warning says that some may be missing. Or it is not read in time: no list. A read of a file failed before:
/// that is no reason for it.
fn check_folder() {
    const NODES: usize = 4;
    let folder = |case: &Case| find(&case.root, "many");
    let case = Case::open("many", "large-5m.bin");
    let id = folder(&case);
    case.set(every(Act::Pass));
    let mut whole = api::children(id.clone(), None).unwrap();
    assert_eq!(whole.warning, None);
    let all = whole.rows.len();
    let first = whole.rows.remove(0);
    let abfs_app::rows::Value::Str(first) = first[0].clone() else {
        panic!("{first:?}");
    };
    let mut places = case.rule.lock().unwrap().reads.clone();
    places.dedup();
    case.close();
    assert!(places.len() >= NODES, "{places:?}");
    let (mut unlisted, mut in_part) = (0, 0);
    for place in places.into_iter().take(NODES) {
        let case = Case::open("many", "large-5m.bin");
        let id = folder(&case);
        case.set(every(Act::Fail(SourceError::Io(IoCause::Os(5)))));
        case.read(0, PIECE).expect_err("a failed read");
        assert_eq!(case.state(), State::Unread);
        case.set(at(Some(place), Act::Flip, usize::MAX, Act::Pass));
        match api::children(id.clone(), None) {
            Err(e) => {
                assert_eq!((e.kind, e.cause), (Kind::Damaged, Cause::Damaged), "{e}");
                unlisted += 1;
            }
            Ok(table) => {
                let doubt = api::doubt(id).unwrap().map(|d| d.kind);
                assert_eq!(doubt, Some(DoubtKind::Damaged), "{place}");
                assert!(table.rows.len() < all, "{place}: nothing missing");
                assert!(!table.rows.is_empty(), "{place}: no error, and no entry");
                let warning = table.warning.expect("a warning");
                assert!(warning.ends_with(texts::DISK_DAMAGED), "{warning}");
                in_part += usize::from(warning.starts_with(&texts::left_out(None, true)));
            }
        }
        assert_eq!(case.state(), State::Damaged, "{place}");
        let (_, losses) = losses(&api::snapshot().disks[0]);
        let first = &losses.entries[0];
        let is = (first.what, first.kind, first.path.as_deref());
        assert_eq!(is, (What::Folder, Kind::Damaged, Some("/many")), "{place}");
        case.close();
    }
    assert!(in_part > 0, "no folder listed in part");
    println!(
        "errors: many: ok: a node of a folder wrong, after a failed read: damaged, {in_part} times \
         listed in part, {unlisted} times not at all"
    );

    let case = Case::open("many", "large-5m.bin");
    let id = folder(&case);
    case.set(every(Act::Fail(SourceError::Timeout)));
    let e = api::children(id, None).expect_err("no answer in time");
    assert_eq!((e.kind, case.probes()), (Kind::Timeout, 0), "{e}");
    case.close();
    // A file not listed, by the id it had: whether it is whole cannot be known.
    let case = Case::open("many", "large-5m.bin");
    case.set(every(Act::Fail(SourceError::Timeout)));
    let e = api::open(first, "r").expect_err("no answer in time");
    assert_eq!((e.kind, case.probes()), (Kind::Unread, 0), "{e}");
    assert_eq!(case.state(), State::Unread);
    case.close();
    println!("errors: many: ok: no answer in time: not asked again");
}

/// The file read from its start, the first, second, ... read of the device failing, until none does:
/// an error of the one kind each time, and no wrong byte before it.
fn check_each_read(kind: &str, path: &str) {
    for (act, cause) in [
        (Act::Flip, Cause::Damaged),
        (medium(), Cause::Medium),
        (Act::Fail(SourceError::Gone), Cause::Gone),
    ] {
        let mut failed = 0;
        loop {
            let case = Case::open(kind, path);
            case.set(Rule {
                after: failed,
                ..every(act.clone())
            });
            let read = case.read_all();
            case.close();
            match read {
                Ok(()) => break,
                Err(e) => assert_eq!(e.cause, cause, "{kind}: read {failed}: {act:?}: {e}"),
            }
            failed += 1;
        }
        assert!(failed > 1, "{kind}: the file takes {failed} reads");
        println!("errors: {kind}: ok: {cause:?} at each of {failed} reads");
    }
}

/// A stick that reports a bad sector, then one unplugged in the middle of a file.
fn check_stick() {
    let dir = images().join("smoke");
    let sim = UsbSim::open(&dir.join("smoke.img"), 512).unwrap();
    let handle = sim.handle();
    let disk = UsbDisk::open(sim, "usb:errors").unwrap();
    let source = Aligned::new(disk).unwrap();
    let root = api::open_source(named(Arc::new(source)), "usb:errors".into()).unwrap();
    let file = api::open(find(&root, "large-5m.bin"), "r").unwrap().handle;
    let want = fs::read(dir.join("tree/large-5m.bin")).unwrap();
    let next = || When::Cbw(handle.commands().len() as u64);

    handle.schedule(next(), Fault::Sense(MEDIUM_ERROR));
    let e = api::read(file, 0, PIECE).expect_err("a bad sector");
    assert_eq!((e.kind, e.cause), (Kind::Io, Cause::Medium), "{e}");
    assert!(e.msg.contains("sense key 0x03"), "{e}");
    let damage = api::damage(root.clone()).unwrap();
    assert!(!damage.has(Origin::Found), "{damage:?}");

    let got = api::read(file, 0, PIECE).unwrap_or_else(|e| panic!("{e}"));
    assert!(got == want[..PIECE], "the first piece");
    handle.schedule(next(), Fault::Gone);
    let e = api::read(file, PIECE as u64, PIECE).expect_err("unplugged");
    assert_eq!((e.kind, e.cause), (Kind::Gone, Cause::Gone), "{e}");
    assert!(api::roots(None).unwrap().rows.is_empty(), "gone");
    let damage = api::damage(root.clone()).unwrap();
    assert_eq!(damage.state(), State::Unread, "{damage:?}");
    api::close(root).unwrap();
    println!("errors: stick: ok: a bad sector, then unplugged");
}

/// What the list of @disk says.
fn losses(disk: &Disk) -> (Listed, Losses) {
    let listed = disk.listed.expect("a list");
    let losses = api::losses(listed.list).expect("a list that is kept");
    assert_eq!(losses.counts, listed.counts);
    (listed, losses)
}

/// The list of a disk, from its first open to the next one after an unplug. The first check of the
/// process, as the list lasts as long.
fn check_losses() {
    let (dev, rule) = source("smoke", every(Act::Pass));
    let root = api::open_source(dev, "errors".into()).unwrap();
    let set = |act| *rule.lock().unwrap() = every(act);
    let open = |path: &str| api::open(find(&root, path), "r").unwrap().handle;
    let of_open = || losses(&api::snapshot().disks[0]);
    let is = |losses: &Losses| -> Vec<(String, Kind, Cause)> {
        let entries = losses.entries.iter();
        entries
            .map(|e| (e.path.clone().unwrap(), e.kind, e.cause))
            .collect()
    };
    let (large, second, random) = (
        open("large-5m.bin"),
        open("large-5m.bin"),
        open("random-1m.bin"),
    );
    let (hello, late) = (open("hello.txt"), open("empty"));
    let not_asked = find(&root, "link-to-hello");
    api::read(large, 0, PIECE).unwrap();
    assert_eq!(of_open().1, Losses::default(), "nothing failed");
    assert!(!api::status().contains("So far"), "{}", api::status());

    // Half of it was read; the other handle and the next read meet the same file.
    set(Act::Flip);
    for (handle, at) in [(large, 2 << 20), (large, 3 << 20), (second, 4 << 20)] {
        api::read(handle, at, PIECE).expect_err("wrong bytes");
    }
    let damaged = ("/large-5m.bin".to_string(), Kind::Damaged, Cause::Damaged);
    assert_eq!(is(&of_open().1), std::slice::from_ref(&damaged));
    set(medium());
    api::read(random, 0, PIECE).expect_err("a bad sector");
    let bad = ("/random-1m.bin".to_string(), Kind::Io, Cause::Medium);
    assert_eq!(is(&of_open().1), [damaged.clone(), bad.clone()]);
    let line = "So far: 1 file damaged, 1 file not completely read.";
    assert!(api::status().contains(line), "{}", api::status());

    // The stick is pulled: what was being read is listed, not what is asked for then.
    set(Act::Fail(SourceError::Gone));
    let e = api::read(large, 1 << 20, PIECE).expect_err("gone");
    assert_eq!(e.kind, Kind::Gone, "{e}");
    api::read(hello, 0, PIECE).expect_err("gone");
    api::open(not_asked, "r").expect_err("gone");
    api::children(format!("{root}:1:4096"), None).expect_err("gone");
    let gone = |path: &str| (path.to_string(), Kind::Gone, Cause::Gone);
    let mut want = vec![damaged, bad, gone("/hello.txt")];
    let (listed, losses_then) = of_open();
    assert_eq!(is(&losses_then), want);

    api::close(root.clone()).unwrap();
    let snapshot = api::snapshot();
    assert_eq!((snapshot.disks.len(), snapshot.closed.len()), (0, 1));
    assert_eq!(snapshot.closed[0].access, Access::Closed);
    assert_eq!(snapshot.closed[0].state, DiskState::DamageFound);
    let (closed, losses_closed) = losses(&snapshot.closed[0]);
    assert_eq!((closed.list, losses_closed), (listed.list, losses_then));
    api::read(late, 0, PIECE).expect_err("closed");
    want.push(gone("/empty"));
    let (_, after) = losses(&api::snapshot().closed[0]);
    assert_eq!(is(&after), want, "a read that fails only after the close");
    let line = "So far: 1 file damaged, 3 files not completely read.";
    assert!(api::status().contains(line), "{}", api::status());

    let (dev, _) = source("smoke", every(Act::Pass));
    assert_eq!(api::open_source(dev, "errors".into()).unwrap(), root);
    let snapshot = api::snapshot();
    assert!(snapshot.closed.is_empty(), "{snapshot:?}");
    let (again, still) = losses(&snapshot.disks[0]);
    assert_eq!((again.list, still), (listed.list, after));
    assert_eq!(snapshot.disks[0].state, DiskState::NoDamageRecorded);
    assert_eq!(snapshot.disks[0].known(), DiskState::DamageFound);
    for handle in [large, second, random, hello, late] {
        api::release(handle).unwrap();
    }
    api::close(root).unwrap();
    println!("errors: list: ok: each file once, after the unplug and the replug too");
}

#[test]
#[ignore = "needs the images of scripts/make-test-image.sh; scripts/host-smoke.sh runs it"]
fn a_failed_read_says_why() {
    check_losses();
    for (kind, path) in [
        ("smoke", "large-5m.bin"),
        ("compressed", "compressible/text-4m.txt"),
        // Compressed and without checksums: only the decompression notices.
        ("nochecksum", "compressible/text-4m.txt"),
    ] {
        check_causes(kind, path);
        check_each_read(kind, path);
        check_passing(kind, path, 1);
    }
    // With a checksum the engine reads again itself, more than once.
    check_passing("smoke", "large-5m.bin", 2);
    let twice = Case::open("nochecksum", "compressible/text-4m.txt");
    twice.set(at(None, Act::Flip, 2, Act::Pass));
    let e = twice.read(0, LARGE).expect_err("wrong again");
    assert_eq!(e.kind, Kind::Damaged, "{e}");
    assert_eq!(twice.state(), State::Damaged);
    twice.close();
    check_open("smoke");
    check_open_fails("smoke");
    check_folder();
    check_stick();
    println!("errors: passed");
}
