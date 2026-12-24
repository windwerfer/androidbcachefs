// SPDX-License-Identifier: GPL-2.0-only
//! `Volume` on the smoke image of scripts/make-test-image.sh, through a `FileSource` and through
//! `UsbDisk<UsbSim>` at 512- and 4096-byte blocks: its label and UUID, and every entry of the tree
//! the image was made from (`tree/` beside it) by stat, read_dir, lookup (and a missing name),
//! read_at at offsets and lengths that cross blocks and the largest IO, and read_link; every one
//! judged sound; the calls refused on the wrong kind of inode; nothing written. Ignored unless run with `--ignored`, as it needs the image:
//! scripts/host-smoke.sh makes it and runs this with `ABFS_FS_READ_IMAGES` set to its directory.

use std::ffi::{CString, OsStr, OsString};
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use abfs_block_source::FileSource;
use abfs_block_source::usb::disk::UsbDisk;
use abfs_fs_read::{DoubtKind, Kind, MAX_IO_SIZE, NamedSource, Stat, SubvolInum, Timespec, Volume};
use abfs_usb_sim::{Event, SimHandle, UsbSim};
use bcachefs_kernel::os::block_source::Aligned;

/// What scripts/make-test-image.sh gives the smoke image: `--fs_label` and `--uuid`.
const LABEL: &[u8] = b"abfs-smoke";
const UUID: [u8; 16] = [
    0x8a, 0x3c, 0x1e, 0x52, 0x6b, 0x0d, 0x4c, 0x3f, 0x9f, 0x1e, 0x01, 0x23, 0x45, 0x67, 0x89, 0xab,
];

/// An inode no test image has.
const NO_SUCH_INODE: u64 = 1 << 40;

/// The lengths a file is read in, whole: one byte, an odd one that crosses blocks, and one over
/// the largest IO.
const READ_LENGTHS: [usize; 3] = [1, 4099, MAX_IO_SIZE + 3];

/// The largest file read a byte at a time: one engine read per byte.
const BYTEWISE_MAX: usize = 8192;

fn mtime(meta: &fs::Metadata) -> Timespec {
    Timespec {
        sec: meta.mtime(),
        nsec: meta.mtime_nsec() as u32,
    }
}

/// @rel's file of the tree, @want, read by @vol at @inum: as a whole in pieces of each of
/// `READ_LENGTHS`, and at offsets around its end.
fn check_file(vol: &mut Volume, inum: SubvolInum, rel: &Path, want: &[u8]) {
    let size = want.len() as u64;
    for len in READ_LENGTHS {
        if len == 1 && want.len() > BYTEWISE_MAX {
            continue;
        }
        let mut got = Vec::with_capacity(want.len());
        let mut buf = vec![0xAA; len];
        loop {
            let n = vol
                .read_at(inum, got.len() as u64, &mut buf)
                .unwrap_or_else(|e| panic!("{}: read_at {}: {e}", rel.display(), got.len()));
            if n == 0 {
                break;
            }
            got.extend_from_slice(&buf[..n]);
        }
        assert!(got == want, "{}: read in pieces of {len}", rel.display());
    }
    let mut buf = [0xAA; 10];
    for offset in [size / 3, size.saturating_sub(1), size, size + 100, u64::MAX] {
        let n = vol
            .read_at(inum, offset, &mut buf)
            .unwrap_or_else(|e| panic!("{}: read_at {offset}: {e}", rel.display()));
        let from = offset.min(size) as usize;
        let expect = &want[from..(from + buf.len()).min(want.len())];
        assert_eq!(&buf[..n], expect, "{}: 10 bytes at {offset}", rel.display());
    }
}

/// The calls on @inum, of @kind, that need another kind are refused, the image unharmed.
fn check_refused(vol: &mut Volume, inum: SubvolInum, kind: Kind, rel: &Path) {
    let mut buf = [0; 16];
    if kind != Kind::Dir {
        let e = vol.read_dir(inum).expect_err("read_dir of a non-directory");
        assert!(
            e.to_string().ends_with("not a Dir"),
            "{}: {e}",
            rel.display()
        );
        let e = vol
            .lookup(inum, OsStr::new("x"))
            .expect_err("lookup in a non-directory");
        assert!(
            e.to_string().ends_with("not a Dir"),
            "{}: {e}",
            rel.display()
        );
    }
    if kind != Kind::File {
        let e = vol
            .read_at(inum, 0, &mut buf)
            .expect_err("read_at of a non-file");
        assert!(
            e.to_string().ends_with("not a File"),
            "{}: {e}",
            rel.display()
        );
    }
    if kind != Kind::Symlink {
        let e = vol.read_link(inum).expect_err("read_link of a non-symlink");
        assert!(
            e.to_string().ends_with("not a Symlink"),
            "{}: {e}",
            rel.display()
        );
    }
}

/// The directory @dir of @vol against @tree's directory @rel, recursively; the number of entries.
/// A directory's mode and mtime are not compared: format makes lost+found itself.
fn check_dir(vol: &mut Volume, dir: SubvolInum, tree: &Path, rel: &Path) -> usize {
    let entries = vol
        .read_dir(dir)
        .unwrap_or_else(|e| panic!("{}: read_dir: {e}", rel.display()));
    let mut want: Vec<OsString> = fs::read_dir(tree.join(rel))
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    want.sort_by(|a, b| a.as_bytes().cmp(b.as_bytes()));
    let names: Vec<&OsString> = entries.iter().map(|e| &e.name).collect();
    assert_eq!(
        names.iter().map(|n| n.as_bytes()).collect::<Vec<_>>(),
        want.iter().map(|n| n.as_bytes()).collect::<Vec<_>>(),
        "{}: entries",
        rel.display()
    );

    let missing = vol
        .lookup(dir, OsStr::new("no such entry"))
        .unwrap_or_else(|e| panic!("{}: lookup of a missing name: {e}", rel.display()));
    assert_eq!(missing, None, "{}: a missing name", rel.display());

    let mut count = 0;
    for entry in entries {
        let found = vol
            .lookup(dir, &entry.name)
            .unwrap_or_else(|e| panic!("{}: lookup {:?}: {e}", rel.display(), entry.name));
        assert_eq!(
            found,
            Some(entry.inum),
            "{}: lookup {:?}",
            rel.display(),
            entry.name
        );
        for doubt in [vol.doubt(entry.inum), vol.doubt_of_entry(dir, &entry.name)] {
            let doubt = doubt.unwrap_or_else(|e| panic!("{:?}: {e}", entry.name));
            assert_eq!(doubt, None, "{:?}: on a sound disk", entry.name);
        }
        let rel = rel.join(&entry.name);
        let path = tree.join(&rel);
        let meta = fs::symlink_metadata(&path).unwrap();
        let stat: Stat = vol
            .stat(entry.inum)
            .unwrap_or_else(|e| panic!("{}: stat: {e}", rel.display()));
        count += 1;
        let kind = stat.kind;
        if meta.is_dir() {
            assert_eq!(kind, Kind::Dir, "{}", rel.display());
            count += check_dir(vol, entry.inum, tree, &rel);
        } else if meta.is_file() {
            assert_eq!(kind, Kind::File, "{}", rel.display());
            assert_eq!(stat.mode, meta.mode(), "{}: mode", rel.display());
            assert_eq!(stat.size, meta.len(), "{}: size", rel.display());
            assert_eq!(stat.mtime, mtime(&meta), "{}: mtime", rel.display());
            check_file(vol, entry.inum, &rel, &fs::read(&path).unwrap());
        } else if meta.is_symlink() {
            assert_eq!(kind, Kind::Symlink, "{}", rel.display());
            assert_eq!(stat.mode, meta.mode(), "{}: mode", rel.display());
            assert_eq!(stat.mtime, mtime(&meta), "{}: mtime", rel.display());
            let target = fs::read_link(&path).unwrap();
            assert_eq!(
                stat.size,
                target.as_os_str().len() as u64,
                "{}",
                rel.display()
            );
            let got = vol
                .read_link(entry.inum)
                .unwrap_or_else(|e| panic!("{}: read_link: {e}", rel.display()));
            assert_eq!(got, target.as_os_str(), "{}: target", rel.display());
        } else {
            panic!("{}: a kind the smoke tree does not have", rel.display());
        }
        check_refused(vol, entry.inum, kind, &rel);
    }
    count
}

/// @dev opened as a volume and checked against @tree; closed.
fn check_volume(name: &str, dev: NamedSource, tree: &Path) {
    let sb = abfs_fs_read::read_super(&dev).unwrap_or_else(|e| panic!("{name}: {e}"));
    assert_eq!(
        (sb.label.as_slice(), sb.uuid, sb.needs_passphrase),
        (LABEL, UUID, false),
        "{name}: superblock"
    );
    assert_ne!(sb.internal_uuid, UUID, "{name}: the format makes its own");
    assert_ne!(sb.internal_uuid, [0; 16], "{name}: internal UUID");
    let fs = abfs_fs_read::open_engine(std::slice::from_ref(&dev), None)
        .unwrap_or_else(|e| panic!("{name}: {e}"));
    let mut vol = Volume::new(fs).unwrap_or_else(|e| panic!("{name}: {e}"));
    assert_eq!(vol.label(), LABEL, "{name}: label");
    assert_eq!(vol.uuid(), UUID, "{name}: uuid");

    let root = vol.root();
    let stat = vol
        .stat(root)
        .unwrap_or_else(|e| panic!("{name}: stat of the root: {e}"));
    assert_eq!(stat.kind, Kind::Dir, "{name}: the root");
    check_refused(&mut vol, root, Kind::Dir, Path::new("/"));
    let entries = check_dir(&mut vol, root, tree, Path::new(""));

    let missing = SubvolInum {
        subvol: root.subvol,
        inum: NO_SUCH_INODE,
    };
    let e = vol
        .stat(missing)
        .expect_err("stat of an inode that is not there");
    assert!(e.engine_error().is_some(), "{name}: {e}");
    // By its number alone an inode that is not there is an error, no damage; a name that a listing
    // gave and that is not there is.
    let e = vol.doubt(missing).expect_err("no such inode to judge");
    assert!(e.engine_error().is_some(), "{name}: {e}");
    let gone = vol.doubt_of_entry(root, OsStr::new("no such entry"));
    let kind = gone.unwrap().map(|doubt| doubt.kind);
    assert_eq!(kind, Some(DoubtKind::Damaged), "{name}: a name gone");

    assert_eq!(vol.sectors_written(), 0, "{name}: sectors written");
    let before = vol.damage();
    let closed = vol.close();
    closed.result.unwrap_or_else(|e| panic!("{name}: {e}"));
    assert_eq!(closed.damage, before, "{name}: the close adds nothing");
    println!("image: {name}: ok: {entries} entries");
}

fn named(
    name: &str,
    source: Arc<dyn bcachefs_kernel::os::block_source::BlockSource>,
) -> NamedSource {
    NamedSource {
        name: CString::new(name).unwrap(),
        source,
    }
}

/// The image as a stick of @block_size-byte blocks, and the sim's log.
fn usb(image: &Path, block_size: u32) -> (NamedSource, SimHandle) {
    let sim = UsbSim::open(image, block_size).unwrap();
    let handle = sim.handle();
    let disk = UsbDisk::open(sim, "usb:sim").unwrap();
    let source = Aligned::new(disk).unwrap();
    (named("usb:sim", Arc::new(source)), handle)
}

fn images() -> PathBuf {
    if let Some(dir) = std::env::var_os("ABFS_FS_READ_IMAGES") {
        return dir.into();
    }
    let abfs = std::env::var_os("ABFS").unwrap_or_else(|| "/var/tmp/abfs".into());
    Path::new(&abfs).join("images/smoke")
}

fn main() {
    let run = std::env::args().any(|a| a == "--ignored" || a == "--include-ignored");
    if !run {
        println!(
            "image: ignored: needs the smoke image of scripts/make-test-image.sh \
             (scripts/host-smoke.sh runs it with --ignored)"
        );
        return;
    }
    let dir = images();
    let image = dir.join("smoke.img");
    let tree = dir.join("tree");
    assert!(
        image.is_file() && tree.is_dir(),
        "{} has no smoke.img and tree/: run scripts/make-test-image.sh first",
        dir.display()
    );
    abfs_fs_read::init();

    let file = FileSource::open(&image).unwrap();
    check_volume("file", named("smoke.img", Arc::new(file)), &tree);
    for block_size in [512, 4096] {
        let (dev, handle) = usb(&image, block_size);
        check_volume(&format!("usb-{block_size}"), dev, &tree);
        let refused = handle
            .events()
            .iter()
            .filter(|e| matches!(e, Event::Refused(_) | Event::OutOfStep))
            .count();
        assert_eq!(refused, 0, "usb-{block_size}: commands refused");
    }
    println!("image: passed");
}
