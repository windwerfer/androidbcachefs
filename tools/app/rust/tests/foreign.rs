// SPDX-License-Identifier: GPL-2.0-only
//! What the app says of a disk without bcachefs (plan-goal6 S2): the disk, made here, opened as a stick
//! is, as bytes in memory and as a USB stick in software of 512- and 4096-byte blocks, and named on the
//! screen; a disk of a few bytes; and a read that fails, which is told as that. The part that is ignored
//! needs the smoke image: with the marks of others in front it opens as before, and with a superblock that is
//! wrong the error is the engine's. scripts/host-smoke.sh makes the image and runs both.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use abfs_app::api;
use abfs_app::error::Kind;
use abfs_app::state::Failure;
use abfs_block_source::usb::disk::UsbDisk;
use abfs_block_source::usb::scsi::Command;
use abfs_usb_sim::UsbSim;
use bcachefs_kernel::os::block_source::{Aligned, BlockSource, IoCause, SourceError, check_range};
use bcachefs_kernel::sb::io::BCHFS_MAGIC;

mod disks;

use disks::{images, named};

const DISK_BYTES: usize = 1 << 20;
const BTRFS_AT: usize = 64 << 10;

type Parts<'a> = &'a [(usize, &'a [u8])];

/// The app has one screen: one test at a time.
fn alone() -> MutexGuard<'static, ()> {
    static ONE: Mutex<()> = Mutex::new(());
    ONE.lock().unwrap_or_else(PoisonError::into_inner)
}

fn put(disk: &mut [u8], parts: Parts) {
    for (at, part) in parts {
        disk[*at..at + part.len()].copy_from_slice(part);
    }
}

/// A disk in memory of which the first @times reads that take in the byte @bad.0 fail with @bad.1.
struct Memory {
    bytes: Vec<u8>,
    bad: Option<(u64, SourceError)>,
    times: Mutex<usize>,
}

impl BlockSource for Memory {
    fn size(&self) -> u64 {
        self.bytes.len() as u64
    }

    fn logical_block_size(&self) -> u32 {
        512
    }

    fn read_at(&self, offset: u64, buf: &mut [u8]) -> Result<(), SourceError> {
        check_range(self.size(), offset, buf.len())?;
        if let Some((at, e)) = &self.bad
            && (offset..offset + buf.len() as u64).contains(at)
        {
            let mut times = self.times.lock().unwrap();
            if *times > 0 {
                *times -= 1;
                return Err(e.clone());
            }
        }
        let at = offset as usize;
        buf.copy_from_slice(&self.bytes[at..at + buf.len()]);
        Ok(())
    }
}

/// @bytes of which every read that takes in the byte @at fails with @e.
fn bad(bytes: Vec<u8>, at: usize, e: SourceError) -> Arc<dyn BlockSource> {
    Arc::new(Memory {
        bytes,
        bad: Some((at as u64, e)),
        times: Mutex::new(usize::MAX),
    })
}

fn memory(bytes: Vec<u8>) -> Arc<dyn BlockSource> {
    Arc::new(Memory {
        bytes,
        bad: None,
        times: Mutex::new(0),
    })
}

/// What the app says of a disk without bcachefs, and of no failed read.
const ONLY: &str = "reads only bcachefs";

/// @source refused as @kind, and what the screen says of it.
fn refused(source: Arc<dyn BlockSource>, kind: Kind, what: &str) -> String {
    let e = api::open_source(named(source), "stick".into()).expect_err(what);
    assert_eq!(e.kind, kind, "{what}: {e}");
    let after = api::snapshot();
    assert!(after.disks.is_empty(), "{what}: {after:?}");
    // The useful part first, the device after it.
    let Some(Failure::Other { why, device }) = after.failure else {
        panic!("{what}: {:?}", after.failure);
    };
    assert_eq!(device, "stick", "{what}");
    assert!(
        e.msg.ends_with(&why) && !why.starts_with("stick: "),
        "{what}: {why}"
    );
    let shown = format!("Last failure: {why} (stick)");
    assert!(api::status().contains(&shown), "{what}: {}", api::status());
    e.msg
}

fn check_named(name: &str, parts: Parts) {
    let mut disk = vec![0; DISK_BYTES];
    put(&mut disk, parts);
    let says = refused(memory(disk.clone()), Kind::Unsupported, name);
    assert!(says.contains(ONLY), "{says}");
    assert!(says.contains(name), "{name}: {says}");
    for block in [512, 4096] {
        let sim = UsbSim::new(disk.clone(), block).unwrap();
        let handle = sim.handle();
        let stick = Aligned::new(UsbDisk::open(sim, "usb:sim").unwrap()).unwrap();
        let usb = refused(Arc::new(stick), Kind::Unsupported, name);
        assert_eq!(usb, says, "{name}, blocks of {block}");
        let read = |c: &Command| matches!(c, Command::Read10 { .. });
        assert!(handle.commands().iter().any(read), "{name}");
    }
    println!("foreign: {name}: ok: {says}");
}

fn check_failed_reads() {
    let failing = |at, e, times| {
        Arc::new(Memory {
            bytes: vec![0; DISK_BYTES],
            bad: Some((at, e)),
            times: Mutex::new(times),
        })
    };
    let medium = || SourceError::Io(IoCause::Os(5));
    // In the engine's read of the superblock, and in the app's own.
    for at in [4096, 0, BTRFS_AT as u64] {
        for (e, kind) in [(medium(), Kind::Io), (SourceError::Gone, Kind::Gone)] {
            let says = refused(failing(at, e, usize::MAX), kind, "a failed read");
            assert!(!says.contains(ONLY), "at {at}: {says}");
        }
    }
    // Only the engine's read of the superblock: what was there is not known.
    let says = refused(
        failing(4096, medium(), 1),
        Kind::Io,
        "a read that failed once",
    );
    assert!(!says.contains(ONLY), "{says}");
    // The stick goes away after its first bytes were read, which name something.
    let mut disk = vec![0; DISK_BYTES];
    put(&mut disk, &[(0, b"XFSB")]);
    let gone = bad(disk, BTRFS_AT, SourceError::Gone);
    let says = refused(gone, Kind::Gone, "gone between the reads");
    assert!(!says.contains("XFS"), "{says}");
    println!("foreign: failed reads: ok");
}

#[test]
fn a_disk_without_bcachefs_is_named() {
    let _alone = alone();
    let boot: (usize, &[u8]) = (510, &[0x55, 0xaa]);
    check_named("NTFS", &[(3, b"NTFS    "), (11, &[0, 2, 8]), boot]);
    check_named("exFAT", &[(3, b"EXFAT   "), boot]);
    let fat: &[u8] = &[0, 2, 8, 32, 0, 2, 0, 0, 0, 0, 0xf8];
    check_named("FAT", &[(11, fat), (82, b"FAT32   "), boot]);
    let linux: &[u8] = &[0x83, 0, 0, 0, 0, 4, 0, 0, 0, 2, 0, 0];
    check_named("(MBR)", &[(450, linux), boot]);
    let all: &[u8] = &[0xee, 0, 0, 0, 1, 0, 0, 0, 0xff, 7, 0, 0];
    check_named("(GPT)", &[(450, all), (512, b"EFI PART"), boot]);
    check_named("(GPT)", &[(450, all), (4096, b"EFI PART"), boot]);
    check_named("LUKS encryption", &[(0, b"LUKS\xba\xbe\x00\x02")]);
    check_named("BitLocker encryption", &[(3, b"-FVE-FS-"), boot]);
    check_named("XFS", &[(0, b"XFSB")]);
    check_named("APFS (macOS)", &[(32, b"NXSB\x00\x10")]);
    check_named("HFS+ (macOS)", &[(1024, b"H+\x00\x04")]);
    check_named("F2FS", &[(1024, &[0x10, 0x20, 0xf5, 0xf2])]);
    let ext: Parts = &[
        (1056, &[0, 0x80]),
        (1064, &[0, 0x20]),
        (1080, &[0x53, 0xef]),
    ];
    check_named("ext2/ext3/ext4", ext);
    check_named("btrfs", &[(BTRFS_AT + 64, b"_BHRfS_M")]);
    check_named("not known to this app", &[]);
    let noise = vec![0xa5; 100_000];
    check_named("not known to this app", &[(0, &noise)]);

    for bytes in [512, 1024, 3584, 4096, 4608, 8192, BTRFS_AT, BTRFS_AT + 512] {
        let says = refused(memory(vec![0; bytes]), Kind::Unsupported, "a short disk");
        assert!(says.contains("not known to this app"), "{bytes}: {says}");
        let mut disk = vec![0; bytes];
        put(&mut disk, &[(0, b"XFSB")]);
        let says = refused(memory(disk), Kind::Unsupported, "a short disk");
        assert!(says.contains("XFS"), "{bytes}: {says}");
    }
    println!("foreign: short disks: ok");
    check_failed_reads();
}

#[test]
#[ignore = "needs the images of scripts/make-test-image.sh; scripts/host-smoke.sh runs it"]
fn a_disk_with_bcachefs_is_read_as_before() {
    let _alone = alone();
    let image = std::fs::read(images().join("smoke/smoke.img")).unwrap();
    let with = |parts: Parts| {
        let mut disk = image.clone();
        put(&mut disk, parts);
        memory(disk)
    };
    let table: &[u8] = &[0xee, 0, 0, 0, 1, 0, 0, 0, 0xff, 7, 0, 0];
    let others: Parts = &[
        (3, b"NTFS    "),
        (11, &[0, 2, 8]),
        (450, table),
        (510, &[0x55, 0xaa]),
        (512, b"EFI PART"),
    ];
    let root = api::open_source(named(with(others)), "stick".into()).expect("bcachefs");
    assert_eq!(api::snapshot().failure, None);
    api::close(root).unwrap();

    const LAYOUT: usize = 3584;
    const SUPER: usize = 4096;
    const MAGIC: usize = 24;
    let (gone, wrong): (&[u8], &[u8]) = (&[0; 16], &[0xff; 16]);
    // Neither copy of the layout can be used, but one still says whose it is.
    for left in [
        [(SUPER, wrong), (LAYOUT, gone)],
        [(SUPER + MAGIC, gone), (LAYOUT + 16, wrong)],
    ] {
        let e =
            api::open_source(named(with(&left)), "stick".into()).expect_err("a wrong superblock");
        assert!(e.msg.contains("reading the superblock"), "{left:?}: {e}");
    }
    let none: Parts = &[(SUPER + MAGIC, gone), (LAYOUT, gone)];
    let says = refused(with(none), Kind::Unsupported, "no mark of bcachefs");
    assert!(says.contains("not known to this app"), "{says}");

    // Damaged, and a bad place where btrfs would be: not looked at, and not told instead.
    let mut damaged = image.clone();
    put(&mut damaged, &[(SUPER, wrong), (LAYOUT, gone)]);
    let source = bad(damaged, BTRFS_AT, SourceError::Io(IoCause::Os(5)));
    let e = api::open_source(named(source), "stick".into()).expect_err("a wrong superblock");
    assert!(e.msg.contains("reading the superblock"), "{e}");

    // Every superblock's mark wiped, the layout's left.
    let mut wiped = image.clone();
    for sector in wiped.as_chunks_mut::<512>().0 {
        if sector[MAGIC..].starts_with(&BCHFS_MAGIC) {
            sector[MAGIC..MAGIC + 16].fill(0);
        }
    }
    assert!(wiped[LAYOUT..].starts_with(&BCHFS_MAGIC));
    let e = api::open_source(named(memory(wiped.clone())), "stick".into()).expect_err("wiped");
    assert!(e.msg.contains("reading the superblock"), "{e}");
    let fat: &[u8] = &[0x0c, 0, 0, 0, 0, 8, 0, 0, 0, 8, 0, 0];
    put(&mut wiped, &[(450, fat), (510, &[0x55, 0xaa])]);
    let says = refused(memory(wiped), Kind::Unsupported, "partitioned since");
    assert!(
        says.contains("(MBR)") && says.contains("earlier bcachefs"),
        "{says}"
    );
    println!("foreign: bcachefs: ok");
}
