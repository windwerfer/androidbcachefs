// SPDX-License-Identifier: GPL-2.0-only
//! Why a read failed, as the app's logic is told it (plan-damage D3): a source that serves an image
//! and, once told, changes or fails the reads that follow, and a USB stick in software. Wrong bytes
//! are `Damaged`, plain and compressed, with a checksum and without one; a bad sector is told from a
//! device that is gone, and that from any other failure; and where several come together damage wins,
//! while a device that is gone is never called damage. In every case what is given out with success is
//! what the tree has. Ignored unless run with `--ignored`, as it needs the images:
//! scripts/host-smoke.sh makes them and runs this with `ABFS_APP_IMAGES` set to their directory.

use std::fs;
use std::sync::{Arc, Mutex};

use abfs_app::api;
use abfs_app::error::{AppError, Kind};
use abfs_block_source::FileSource;
use abfs_block_source::usb::disk::UsbDisk;
use abfs_fs_read::{Cause, Origin, State};
use abfs_usb_sim::{Fault, MEDIUM_ERROR, UsbSim, When};
use bcachefs_kernel::os::block_source::{Aligned, IoCause, SourceError};

mod acting;

use acting::{Act, Acting, Rule, every, find, images, named};

/// A read the size a provider's proxy asks for, and one of many extents.
const PIECE: usize = 128 * 1024;
const LARGE: usize = 1 << 20;

/// A file of the image KIND, opened on a source that passes every read until told otherwise.
struct Case {
    root: String,
    handle: u64,
    want: Vec<u8>,
    rule: Arc<Mutex<Rule>>,
}

impl Case {
    fn open(kind: &str, path: &str) -> Case {
        let dir = images().join(kind);
        let rule = Arc::new(Mutex::new(every(Act::Pass)));
        let source = Acting {
            image: FileSource::open(&dir.join(format!("{kind}.img"))).unwrap(),
            rule: Arc::clone(&rule),
        };
        let root = api::open_source(named(Arc::new(source)), "errors".into())
            .unwrap_or_else(|e| panic!("{kind}: {e}"));
        let handle = api::open(find(&root, path), "r")
            .unwrap_or_else(|e| panic!("{kind}: {path}: {e}"))
            .handle;
        let want = fs::read(dir.join("tree").join(path)).unwrap();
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
    let mixed = |first, rest| Rule {
        after: 0,
        place: None,
        first,
        rest,
    };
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
            Kind::Io,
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

#[test]
#[ignore = "needs the images of scripts/make-test-image.sh; scripts/host-smoke.sh runs it"]
fn a_failed_read_says_why() {
    for (kind, path) in [
        ("smoke", "large-5m.bin"),
        ("compressed", "compressible/text-4m.txt"),
        // Compressed and without checksums: only the decompression notices.
        ("nochecksum", "compressible/text-4m.txt"),
    ] {
        check_causes(kind, path);
        check_each_read(kind, path);
    }
    check_stick();
    println!("errors: passed");
}
