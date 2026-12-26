// SPDX-License-Identifier: GPL-2.0-only
//! The rescue read (plan-damage D6, `Volume::rescue_at`) on images: what it gives of a damaged file is,
//! byte for byte, the file outside the gaps it names and zeroes in them, however it is cut; the gaps
//! are the units that were damaged and no more; a normal read of the same file still fails.
//!
//! - every file of every kind of image, undamaged: no gap;
//! - wrong bytes and bad sectors in data, at the start, in the middle, at the end and in two places:
//!   plain, encrypted, compressed, and compressed without checksums, where the unit is the whole
//!   extent; and plain without checksums, where it is a block, and where wrong bytes are not noticed;
//! - an extent gone, extents marked as lost, a node of the extents that cannot be read or only failed
//!   its checksum;
//! - the root of the extents lost; a node in the middle, beside which every file is whole; the second of
//!   the nodes of one file, read in small steps;
//! - a device that goes away, does not answer or gives an unknown error at any read: an error, also if it
//!   gives wrong bytes in between; a sector that fails once: no gap;
//! - files that the format does not make, written by the engine to a copy of the image: with holes,
//!   of 1 PiB, with shared data (gone, or marked as not found), with its data in the btree, and of
//!   very many extents.
//!
//! Ignored unless run with `--ignored`, as it needs the images: scripts/host-smoke.sh makes them
//! and runs this with `ABFS_APP_IMAGES` set to their directory. Every part runs, also after one that
//! failed; names of parts after `--ignored` run only those ([`PARTS`]).

use std::collections::HashSet;
use std::ffi::{CString, OsStr};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::sync::{Arc, Mutex};

use abfs_block_source::FileSource;
use abfs_fs_read::{Cause, DoubtKind, Gaps, Origin, Sign, SubvolInum, Volume, init, open_engine};
use abfs_usb_sim::MEDIUM_ERROR;
use bcachefs_kernel::btree::bkey::prelude::*;
use bcachefs_kernel::btree::bkey::spos;
use bcachefs_kernel::btree::iter::{BtreeIter, BtreeIterFlags, CommitFlags, UpdateTriggerFlags};
use bcachefs_kernel::btree_trans;
use bcachefs_kernel::data::extents_format::{InlineDataCsum, InlineDataV2};
use bcachefs_kernel::data::inline_data::InlineDataMut;
use bcachefs_kernel::data::{io_misc, reflink};
use bcachefs_kernel::errcode::Errcode;
use bcachefs_kernel::format::{Bkey, BkeyType, Btree, MetadataVersion, SbFeature};
use bcachefs_kernel::fs::{Fs, OpenFs};
use bcachefs_kernel::opts::OptsGiven;
use bcachefs_kernel::os::block_source::{BlockSource, IoCause, SourceError};
use bcachefs_kernel::posix::{dirent, inode, inode_opts, str_hash};

mod disks;
mod nodes;

use disks::{images, named};
use nodes::{
    Node, Patch, SECTOR, block_of, extent_gone, extents_lost, keys, keys_gone, leaves, name, nodes,
    summed,
};

/// Set for the child that writes: the image, a copy made for it.
const WRITER_ENV: &str = "ABFS_RESCUE_WRITER";
/// Set for the child that runs one part: its name.
const PART_ENV: &str = "ABFS_RESCUE_PART";
/// As much as Android's proxy asks for.
const PIECE: usize = 128 * 1024;
/// How many bytes at the start of a read are made wrong: a compressed extent's header among them.
const FLIPPED: u64 = 24;
const MIB: u64 = 1 << 20;
const PIB: u64 = 1 << 50;
/// Where a btree node has its magic, after its checksum.
const MAGIC_AT: u64 = 16;
/// How far around the ends of a gap small cuts are tried.
const AROUND: u64 = 1500;

const LARGE: &str = "large-5m.bin";
const TEXT: &str = "compressible/text-4m.txt";
const SMALL: &str = "hello.txt";
const EMPTY: &str = "empty";
const ODD: &str = "nested/level1/level2/odd-4097.bin";
const ODD_SIZE: u64 = 4097;
const RANDOM: &str = "random-1m.bin";
/// Made of [`PIECES`] times the first [`PIECE_BYTES`] of [`ODD`], each an extent of its own.
const CUT: &str = "nested/top.txt";
const PIECES: u64 = 12_000;
const PIECE_BYTES: u64 = 4096;

/// What a read gives.
#[derive(Clone, Debug)]
enum Turn {
    Right,
    Wrong,
    Fails(SourceError),
}

/// What is wrong with a device.
#[derive(Default)]
struct Faults {
    patches: Vec<Patch>,
    /// A read of a byte of the range fails.
    bad: Vec<(Range<u64>, SourceError)>,
    /// The reads of a byte of the range give these by turns.
    turns: Option<(Range<u64>, [Turn; 2])>,
    /// Every read fails after so many.
    after: Option<(usize, SourceError)>,
}

/// An image with @faults, and the reads since they were set. The file is never changed.
struct Disk {
    image: FileSource,
    state: Mutex<(Faults, Vec<Range<u64>>)>,
}

impl Disk {
    fn set(&self, faults: Faults) {
        *self.state.lock().unwrap() = (faults, Vec::new());
    }

    fn reads(&self) -> Vec<Range<u64>> {
        self.state.lock().unwrap().1.clone()
    }
}

impl BlockSource for Disk {
    fn size(&self) -> u64 {
        self.image.size()
    }

    fn logical_block_size(&self) -> u32 {
        self.image.logical_block_size()
    }

    fn read_at(&self, offset: u64, buf: &mut [u8]) -> Result<(), SourceError> {
        let mut state = self.state.lock().unwrap();
        let (faults, reads) = &mut *state;
        let end = offset + buf.len() as u64;
        reads.push(offset..end);
        if let Some((after, e)) = &faults.after
            && reads.len() > *after
        {
            return Err(e.clone());
        }
        let mut bad = faults.bad.iter();
        if let Some((_, e)) = bad.find(|(bad, _)| bad.start < end && offset < bad.end) {
            return Err(e.clone());
        }
        let mut wrong = None;
        if let Some((range, turns)) = &faults.turns {
            let of = |read: &&Range<u64>| read.start < range.end && range.start < read.end;
            let nth = reads.iter().filter(of).count();
            if nth > 0 && of(&&(offset..end)) {
                match &turns[(nth - 1) % turns.len()] {
                    Turn::Right => {}
                    Turn::Wrong => wrong = Some(range.start.max(offset)..range.end.min(end)),
                    Turn::Fails(e) => return Err(e.clone()),
                }
            }
        }
        self.image.read_at(offset, buf)?;
        if let Some(at) = wrong {
            for b in &mut buf[(at.start - offset) as usize..(at.end - offset) as usize] {
                *b = !*b;
            }
        }
        for (at, bytes) in &faults.patches {
            let from = (*at).max(offset);
            let to = (at + bytes.len() as u64).min(end);
            if from < to {
                buf[(from - offset) as usize..(to - offset) as usize]
                    .copy_from_slice(&bytes[(from - at) as usize..(to - at) as usize]);
            }
        }
        Ok(())
    }
}

/// An image open with faults.
struct Open {
    vol: Volume,
    disk: Arc<Disk>,
}

impl Open {
    fn new(image: &Path, faults: Faults) -> Open {
        let disk = Arc::new(Disk {
            image: FileSource::open(image).unwrap(),
            state: Mutex::new((faults, Vec::new())),
        });
        let dev = named(Arc::clone(&disk) as Arc<_>);
        let vol = open_engine(&[dev], None).and_then(Volume::new);
        Open {
            vol: vol.unwrap_or_else(|e| panic!("{}: {e}", image.display())),
            disk,
        }
    }

    fn patched(image: &Path, patches: Vec<Patch>) -> Open {
        let faults = Faults {
            patches,
            ..Faults::default()
        };
        Open::new(image, faults)
    }

    fn find(&self, path: &str) -> SubvolInum {
        path.split('/').fold(self.vol.root(), |dir, name| {
            let found = self.vol.lookup(dir, OsStr::new(name)).unwrap();
            found.unwrap_or_else(|| panic!("{path}: no {name}"))
        })
    }

    /// The bytes @range of @inum, or fewer at its end, and the gaps in them.
    fn rescue(&mut self, inum: SubvolInum, range: Range<u64>, gaps: &mut Gaps) -> Vec<u8> {
        let mut buf = vec![0xee; (range.end - range.start) as usize];
        let read = self.vol.rescue_at(inum, range.start, &mut buf, gaps);
        buf.truncate(read.unwrap_or_else(|e| panic!("{range:?}: {e}")));
        buf
    }

    /// The bytes @range of @inum read @step at a time, from the last to the first, and the gaps.
    fn backwards(&mut self, inum: SubvolInum, range: Range<u64>, step: u64) -> (Vec<u8>, Gaps) {
        let mut gaps = Gaps::default();
        let mut parts = Vec::new();
        let mut end = range.end;
        while end > range.start {
            let start = end.saturating_sub(step).max(range.start);
            parts.push(self.rescue(inum, start..end, &mut gaps));
            end = start;
        }
        parts.reverse();
        (parts.concat(), gaps)
    }

    /// @path is @want outside its gaps and zeroes in them, whole and in pieces of any size: the gaps.
    fn check(&mut self, what: &str, path: &str, want: &[u8]) -> Gaps {
        let inum = self.find(path);
        let size = want.len() as u64;
        let mut gaps = Gaps::default();
        let mut read = Vec::new();
        loop {
            let at = read.len() as u64;
            let piece = self.rescue(inum, at..at + PIECE as u64, &mut gaps);
            if piece.is_empty() {
                break;
            }
            read.extend(piece);
        }
        let all = || gaps.lost.as_slice().iter().chain(gaps.unknown.as_slice());
        let mut expected = want.to_vec();
        for gap in all() {
            assert!(gap.end <= size, "{what}: {path}: {gap:?} of {size}");
            expected[gap.start as usize..gap.end as usize].fill(0);
        }
        assert!(read == expected, "{what}: {path}: wrong bytes, {gaps:?}");
        for step in [100_003, 3 * MIB + 1] {
            let (cut, cut_gaps) = self.backwards(inum, 0..size, step);
            assert!(cut == read, "{what}: {path}: other bytes by {step}");
            assert_eq!(cut_gaps, gaps, "{what}: {path}: by {step}");
        }
        for edge in all().flat_map(|gap| [gap.start, gap.end]).take(4) {
            let near = edge.saturating_sub(AROUND)..(edge + AROUND).min(size);
            let (cut, _) = self.backwards(inum, near.clone(), 777);
            let whole = &read[near.start as usize..near.end as usize];
            assert!(cut == whole, "{what}: {path}: other bytes at {near:?}");
        }
        gaps
    }

    /// A normal read of the whole of @path.
    fn read(&mut self, path: &str, size: usize) -> Result<Vec<u8>, abfs_fs_read::Error> {
        let inum = self.find(path);
        let mut buf = vec![0; size];
        let n = self.vol.read_at(inum, 0, &mut buf)?;
        buf.truncate(n);
        Ok(buf)
    }

    fn doubt(&self, path: &str) -> Option<DoubtKind> {
        self.vol.doubt(self.find(path)).unwrap().map(|d| d.kind)
    }

    fn missing(&self, path: &str) -> Option<u64> {
        self.vol.missing(self.find(path)).unwrap()
    }

    /// Where on the device the data of the byte @at of @path is: what is read for it alone.
    fn place(&mut self, path: &str, at: u64) -> Range<u64> {
        let inum = self.find(path);
        // The first read may need btree nodes too.
        for _ in 0..2 {
            self.disk.set(Faults::default());
            assert_eq!(self.vol.read_at(inum, at, &mut [0]).unwrap(), 1);
        }
        let reads = self.disk.reads();
        assert!(!reads.is_empty(), "{path} at {at}");
        reads[0].start..reads[reads.len() - 1].end
    }

    fn close(self) {
        self.vol.close().result.unwrap();
    }

    /// As [`Self::close`], of a disk whose btrees the engine had to put right in memory, as one that lost a root:
    /// it may tell that when it stops.
    fn close_repaired(self) {
        if let Err(e) = self.vol.close().result {
            let told = Errcode::shutdown_with_errors_fixed;
            assert!(e.engine_error().is_some_and(|e| e.matches(told)), "{e}");
        }
    }
}

fn medium() -> SourceError {
    SourceError::Io(IoCause::Sense {
        key: MEDIUM_ERROR.key,
        asc: MEDIUM_ERROR.asc,
        ascq: MEDIUM_ERROR.ascq,
    })
}

/// An image of scripts/make-test-image.sh, what is in it, and its bytes.
struct Image {
    what: &'static str,
    path: PathBuf,
    tree: PathBuf,
    bytes: Vec<u8>,
}

impl Image {
    fn of(kind: &'static str, file: &str) -> Image {
        let dir = images().join(kind);
        Image {
            what: kind,
            path: dir.join(file),
            tree: dir.join("tree"),
            bytes: std::fs::read(dir.join(file)).unwrap(),
        }
    }

    fn file(&self, path: &str) -> Vec<u8> {
        std::fs::read(self.tree.join(path)).unwrap()
    }

    /// The nodes that an open and the reads of @paths read.
    fn nodes(&self, paths: &[&str]) -> Vec<Node> {
        nodes_read(&self.path, &self.bytes, paths)
    }

    /// The first bytes of each of @places wrong.
    fn flipped(&self, places: &[Range<u64>]) -> Faults {
        let flip = |place: &Range<u64>| {
            let bytes = &self.bytes[place.start as usize..(place.start + FLIPPED) as usize];
            (place.start, bytes.iter().map(|b| !b).collect())
        };
        Faults {
            patches: places.iter().map(flip).collect(),
            ..Faults::default()
        }
    }
}

/// One block of each of @places cannot be read.
fn unreadable(places: &[Range<u64>]) -> Faults {
    let bad = |place: &Range<u64>| (place.start..place.start + 1, medium());
    Faults {
        bad: places.iter().map(bad).collect(),
        ..Faults::default()
    }
}

fn nodes_read(image: &Path, bytes: &[u8], paths: &[&str]) -> Vec<Node> {
    let mut open = Open::new(image, Faults::default());
    for path in paths {
        let inum = open.find(path);
        open.vol.read_at(inum, 0, &mut [0; 1]).unwrap();
        // Its extents to the end, and what they point to.
        open.vol.missing(inum).unwrap();
        open.vol.doubt(inum).unwrap();
    }
    let reads: Vec<u64> = open.disk.reads().iter().map(|r| r.start).collect();
    open.close();
    nodes(bytes, &reads)
}

/// The bytes of the extent of the inode @inum that has the byte @at, by the keys on the disk.
fn extent(image: &Image, nodes: &[Node], inum: u64, at: u64) -> Range<u64> {
    let mut found = None;
    for node in leaves(nodes, Btree::extents) {
        for bset in &node.bsets {
            for (_, key) in keys(&image.bytes, node, *bset) {
                let end = key.p.offset * SECTOR as u64;
                let start = end - u64::from(key.size) * SECTOR as u64;
                if key.p.inode == inum && (start..end).contains(&at) {
                    // A later set of keys replaces an earlier one.
                    found = Some(start..end);
                }
            }
        }
    }
    found.unwrap_or_else(|| panic!("{}: no extent at {at}", image.what))
}

/// Every regular file below @dir, a folder of the tree @image was made from: no gap, nothing missing.
fn check_sound(image: &Image, open: &mut Open, dir: &str) -> usize {
    let mut files = 0;
    for entry in std::fs::read_dir(image.tree.join(dir)).unwrap() {
        let entry = entry.unwrap();
        let path = match dir {
            "" => entry.file_name().into_string().unwrap(),
            _ => format!("{dir}/{}", entry.file_name().to_str().unwrap()),
        };
        let kind = entry.file_type().unwrap();
        if kind.is_dir() {
            files += check_sound(image, open, &path);
        } else if kind.is_file() {
            let gaps = open.check(image.what, &path, &image.file(&path));
            assert!(gaps.is_empty(), "{}: {path}: {gaps:?}", image.what);
            assert_eq!(gaps.lost.bytes() + gaps.unknown.bytes(), 0);
            assert_eq!(open.missing(&path), Some(0), "{}: {path}", image.what);
            files += 1;
        }
    }
    files
}

/// Damage to the data of @path, by @fault at the places on the device that have the bytes @at: the gaps
/// are the units of those, @unit or if that is None the extents.
fn check_data(
    image: &Image,
    path: &str,
    what: &str,
    unit: Option<u64>,
    fault: impl Fn(&[Range<u64>]) -> Faults,
) {
    let want = image.file(path);
    let size = want.len() as u64;
    // Of an encrypted disk the test cannot read the keys: the gap is one extent, wherever it begins.
    let known = image.what != "encrypted";
    let nodes = if known {
        image.nodes(&[path])
    } else {
        Vec::new()
    };
    let mut open = Open::new(&image.path, Faults::default());
    let inum = open.find(path);
    for at in [
        vec![0],
        vec![size / 2],
        vec![size - 1],
        vec![size / 5, size - size / 5],
    ] {
        let places: Vec<_> = at.iter().map(|at| open.place(path, *at)).collect();
        open.disk.set(fault(&places));
        let gaps = open.check(image.what, path, &want);
        assert!(gaps.unknown.as_slice().is_empty(), "{what} at {at:?}");
        let lost = gaps.lost.as_slice();
        assert_eq!(lost.len(), at.len(), "{what} at {at:?}: {lost:?}");
        for (at, lost) in at.iter().zip(lost) {
            assert!(lost.contains(at), "{what} at {at}: {lost:?}");
            let one = match unit {
                Some(unit) => Some(at - at % unit..at - at % unit + unit),
                None if known => Some(extent(image, &nodes, inum.inum, *at)),
                None => None,
            };
            if let Some(one) = one {
                assert_eq!(*lost, one.start..one.end.min(size), "{what} at {at}");
            }
        }
        let e = open.read(path, want.len()).unwrap_err();
        assert!(
            matches!(e.cause(), Cause::Damaged | Cause::Medium),
            "{what}: a normal read: {e}"
        );
        println!(
            "rescue: {}: ok: {path}: {what} at {at:?}: {} bytes lost, {lost:?}",
            image.what,
            gaps.lost.bytes()
        );
    }
    // The damage gone, so are the gaps: nothing of them is kept.
    open.disk.set(Faults::default());
    assert!(open.check(image.what, path, &want).is_empty(), "{what}");
    open.close();
}

/// Plain data without a checksum: nothing can notice wrong bytes, and they are given out.
fn check_unnoticed(image: &Image) {
    let mut open = Open::new(&image.path, Faults::default());
    let place = open.place(LARGE, MIB);
    open.disk.set(image.flipped(&[place]));
    let mut want = image.file(LARGE);
    let at = MIB as usize;
    for b in &mut want[at..at + FLIPPED as usize] {
        *b = !*b;
    }
    assert!(open.check(image.what, LARGE, &want).is_empty());
    open.close();
    println!(
        "rescue: {}: ok: wrong bytes without a checksum are not noticed",
        image.what
    );
}

/// What the extents btree of the smoke image says is wrong, its checksums right or not.
fn check_index(image: &Image) {
    let want = image.file(LARGE);
    let size = want.len() as u64;
    let nodes = image.nodes(&[LARGE]);
    let inum = {
        let open = Open::new(&image.path, Faults::default());
        let inum = open.find(LARGE).inum;
        open.close();
        inum
    };

    // One extent gone and nothing says where: it reads as a hole, and only the sum is known.
    let gone = extent_gone(&image.bytes, &nodes, inum).expect("an extent that can be taken out");
    let mut open = Open::patched(&image.path, gone);
    let missing = open.missing(LARGE).expect("a sum");
    let mut gaps = Gaps::default();
    let id = open.find(LARGE);
    let read = open.rescue(id, 0..size, &mut gaps);
    assert!(gaps.is_empty() && missing > 0, "{gaps:?}, {missing}");
    let differ: Vec<usize> = (0..want.len()).filter(|&i| read[i] != want[i]).collect();
    let span = differ[0]..differ[differ.len() - 1] + 1;
    assert!(span.len() as u64 <= missing, "{span:?}, {missing}");
    assert!(read[span.clone()].iter().all(|b| *b == 0), "{span:?}");
    assert_eq!(open.doubt(LARGE), Some(DoubtKind::Damaged));
    open.close();
    println!("rescue: an extent gone: ok: {missing} bytes missing, their place not known");

    let lost = extents_lost(&image.bytes, &nodes, inum);
    assert!(!lost.is_empty());
    let mut open = Open::patched(&image.path, lost);
    let gaps = open.check("extents marked as lost", LARGE, &want);
    assert_eq!(gaps.lost.bytes(), size);
    assert_eq!(open.missing(LARGE), Some(0));
    open.close();
    println!("rescue: extents marked as lost: ok: {size} bytes");

    // Only the checksum of the node is wrong: read as it is, and who asks learns the kind.
    let node = leaves(&nodes, Btree::extents).next().unwrap();
    let csum = vec![(node.at as u64, vec![image.bytes[node.at] ^ 1])];
    let mut open = Open::patched(&image.path, csum);
    assert!(open.check("not verified", LARGE, &want).is_empty());
    assert_eq!(open.doubt(LARGE), Some(DoubtKind::Unverified));
    open.close();
    println!("rescue: a file that cannot be verified: ok: as it is, no gap");
}

/// The only node of the extents of the smoke image, its root, is none any more or lies on a bad sector: all is
/// unknown.
fn check_root(image: &Image) {
    let want = image.file(LARGE);
    let nodes = image.nodes(&[LARGE]);
    let root = leaves(&nodes, Btree::extents).next().unwrap();
    let at = root.at as u64;
    for (how, faults) in [
        ("is none", no_node(image, root)),
        (
            "on a bad sector",
            unreadable(std::slice::from_ref(&(at..at + 1))),
        ),
    ] {
        let mut open = Open::new(&image.path, faults);
        let gaps = open.check(how, LARGE, &want);
        assert_eq!(gaps.unknown.bytes(), want.len() as u64, "{how}: {gaps:?}");
        assert!(gaps.lost.as_slice().is_empty(), "{how}: {gaps:?}");
        open.close_repaired();
        println!("rescue: the root of the extents {how}: ok: all unknown");
    }
}

/// @node without its magic: no node.
fn no_node(image: &Image, node: &Node) -> Faults {
    let at = node.at as u64 + MAGIC_AT;
    let magic = &image.bytes[at as usize..][..8];
    Faults {
        patches: vec![(at, magic.iter().map(|b| !b).collect())],
        ..Faults::default()
    }
}

/// A node in the middle of the extents is none any more: the files that have no key in it are whole, the last
/// one before it too.
fn check_middle(image: &Image) {
    const MIDDLE: &str = "many/file-05000";
    let nodes = image.nodes(&[MIDDLE]);
    let open = Open::new(&image.path, Faults::default());
    let middle = open.find(MIDDLE).inum;
    open.close();
    let inodes = |node: &Node| -> HashSet<u64> {
        let of = node.bsets.iter().flat_map(|b| keys(&image.bytes, node, *b));
        of.map(|(_, key)| key.p.inode).collect()
    };
    let mut extents = leaves(&nodes, Btree::extents);
    let node = extents.find(|n| inodes(n).contains(&middle)).unwrap();
    let within = inodes(node);
    let mut open = Open::new(&image.path, no_node(image, node));
    let (mut whole, mut unknown) = (0, 0);
    for n in 0..10_000 {
        let path = format!("many/file-{n:05}");
        let want = image.file(&path);
        let gaps = open.check("a node in the middle", &path, &want);
        if within.contains(&open.find(&path).inum) {
            assert_eq!(gaps.unknown.bytes(), want.len() as u64, "{path}: {gaps:?}");
            unknown += 1;
        } else {
            assert!(gaps.is_empty(), "{path}: {gaps:?}");
            whole += 1;
        }
    }
    open.close();
    assert!(whole > 0 && unknown > 0, "{whole}, {unknown}");
    println!("rescue: a node in the middle: ok: {unknown} files unknown, {whole} whole");
}

/// The start of an extent is wrong at one read and fails at the next, or fails once and is then right.
fn check_turns(image: &Image, path: &str) {
    let mut open = Open::new(&image.path, Faults::default());
    let inum = open.find(path);
    let place = open.place(path, 0);
    open.close();
    let want = image.file(path);
    for (turns, fine) in [
        ([Turn::Wrong, Turn::Fails(SourceError::Timeout)], false),
        ([Turn::Fails(SourceError::Timeout), Turn::Wrong], false),
        ([Turn::Wrong, Turn::Fails(SourceError::Gone)], false),
        ([Turn::Fails(medium()), Turn::Right], true),
        ([Turn::Wrong, Turn::Right], true),
    ] {
        let mut open = Open::new(&image.path, Faults::default());
        open.disk.set(Faults {
            turns: Some((place.start..place.start + FLIPPED, turns.clone())),
            ..Faults::default()
        });
        let mut gaps = Gaps::default();
        let mut buf = vec![0; MIB as usize];
        let read = open.vol.rescue_at(inum, 0, &mut buf, &mut gaps);
        let _ = open.vol.close();
        assert!(gaps.is_empty(), "{turns:?}: {gaps:?}");
        match read {
            Ok(n) => assert!(fine && buf[..n] == want[..n], "{turns:?}: no error"),
            Err(e) => assert!(!fine && e.device_error().is_some(), "{turns:?}: {e}"),
        }
        println!(
            "rescue: {} by turns {turns:?}: ok: no gap, an error: {}",
            image.what, !fine
        );
    }
}

/// A node of the extents, one of several, that is none any more or lies on a bad sector: what it had is
/// unknown, other files are whole. If the device does not answer there it is an error.
fn check_node(image: &Image) {
    let want = image.file(LARGE);
    let nodes = image.nodes(&[LARGE]);
    let open = Open::new(&image.path, Faults::default());
    let has = |node: &Node, path: &str| {
        let inum = open.find(path).inum;
        let mut bsets = node.bsets.iter();
        bsets.any(|bset| {
            let keys = keys(&image.bytes, node, *bset);
            keys.iter().any(|(_, key)| key.p.inode == inum)
        })
    };
    let mut extents = leaves(&nodes, Btree::extents);
    let node = extents.find(|node| has(node, LARGE)).unwrap();
    let mut files = (0..).map(|n| format!("many/file-{n:05}"));
    let other = files.find(|path| !has(node, path)).unwrap();
    let other = other.as_str();
    open.close();
    let at = node.at as u64;
    let what = format!("{} node at {at}", name(node));
    for (how, faults) in [
        ("is none", no_node(image, node)),
        (
            "on a bad sector",
            unreadable(std::slice::from_ref(&(at..at + 1))),
        ),
    ] {
        let mut open = Open::new(&image.path, faults);
        let gaps = open.check(how, LARGE, &want);
        assert_eq!(gaps.unknown.bytes(), want.len() as u64, "{what} {how}");
        assert!(gaps.lost.as_slice().is_empty(), "{what} {how}: {gaps:?}");
        assert_eq!(open.missing(LARGE), None, "{what} {how}");
        let gaps = open.check(how, other, &image.file(other));
        assert!(gaps.is_empty(), "{what} {how}: {other}: {gaps:?}");
        open.close();
        println!("rescue: {what} {how}: ok: all of {LARGE} unknown, {other} whole");
    }
    let mut open = Open::new(
        &image.path,
        Faults {
            bad: vec![(at..at + 1, SourceError::Timeout)],
            ..Faults::default()
        },
    );
    let inum = open.find(LARGE);
    let mut gaps = Gaps::default();
    let read = open.vol.rescue_at(inum, 0, &mut vec![0; PIECE], &mut gaps);
    assert_eq!(read.unwrap_err().cause(), Cause::Other);
    assert!(gaps.is_empty());
    open.close();
    println!("rescue: {what} does not answer: ok: an error");
}

/// The device fails from the first, second, ... read of a rescue on, one extent being damaged: always an
/// error, and no gap is told.
fn check_errors(image: &Image) {
    let mut open = Open::new(&image.path, Faults::default());
    let inum = open.find(LARGE);
    let place = open.place(LARGE, 0);
    open.close();
    let errors = [
        (SourceError::Gone, Cause::Gone),
        (SourceError::Timeout, Cause::Other),
        (SourceError::Refused, Cause::Other),
        (SourceError::Io(IoCause::Os(5)), Cause::Other),
    ];
    // Of one byte each read counts.
    let lengths = [(2 * MIB as usize, 3), (1, 1)];
    let all = lengths
        .iter()
        .flat_map(|l| errors.iter().map(move |e| (*l, e)));
    for ((len, step), (e, cause)) in all {
        let mut failed = 0;
        for after in (0..).step_by(step) {
            let mut open = Open::new(&image.path, Faults::default());
            open.disk.set(Faults {
                after: Some((after, e.clone())),
                ..image.flipped(std::slice::from_ref(&place))
            });
            let mut gaps = Gaps::default();
            let mut buf = vec![0; len];
            let read = open.vol.rescue_at(inum, 0, &mut buf, &mut gaps);
            let reads = open.disk.reads().len();
            // The close reads nothing that is needed; a device that is gone may make it an error.
            let _ = open.vol.close();
            match read {
                Err(met) => {
                    // Wrong data seen before it in the same try is the cause then.
                    let known = met.cause() == *cause || met.cause() == Cause::Damaged;
                    let said = met.device_error().is_some();
                    assert!(known && said, "{e:?} after {after}: {met}");
                    assert!(gaps.is_empty(), "{e:?} after {after}: {gaps:?}");
                    failed += 1;
                }
                Ok(_) => {
                    assert!(reads <= after, "{e:?} after {after} of {reads}: no error");
                    assert!(!gaps.is_empty(), "{e:?} after {after}");
                    break;
                }
            }
        }
        assert!(failed > 0, "{e:?}");
        println!("rescue: {e:?} while {len} bytes are read: ok: {failed} times an error");
    }
}

/// The inode at @path of a filesystem open for writing.
fn find(fs: &Fs, path: &str) -> SubvolInum {
    path.split('/').fold(SubvolInum::ROOT, |dir, name| {
        let bi = inode::find_by_inum(fs, dir).unwrap();
        let hash = str_hash::hash_info_init(fs, &bi).unwrap();
        dirent::lookup(fs, dir, &hash, OsStr::new(name)).unwrap()
    })
}

/// The child that writes to @image, a copy: a hole of 1 MiB put into [`LARGE`], [`RANDOM`] made 1 PiB
/// long, the data of [`ODD`] shared with [`EMPTY`] and [`CUT`], and that of [`SMALL`] put into its key.
fn writer(image: &Path) {
    init();
    let dev = CString::new(image.to_str().unwrap()).unwrap();
    let mut opts = OptsGiven::default();
    let fs = OpenFs::open([dev.as_c_str()].into_iter(), &mut opts, None).unwrap();
    let sectors = MIB / SECTOR as u64;
    let mut delta = 0;
    io_misc::fcollapse_finsert(&fs, find(&fs, LARGE), sectors, sectors, true, &mut delta).unwrap();

    let (from, to) = (find(&fs, ODD), find(&fs, EMPTY));
    let shared = ODD_SIZE.div_ceil(SECTOR as u64);
    reflink::remap_range(&fs, to, 0, from, 0, shared, ODD_SIZE, &mut delta, false).unwrap();
    // The same data at each place: extents that are never made one.
    let (cut, piece) = (find(&fs, CUT), PIECE_BYTES / SECTOR as u64);
    for n in 0..PIECES {
        let size = (n + 1) * PIECE_BYTES;
        reflink::remap_range(&fs, cut, n * piece, from, 0, piece, size, &mut delta, false).unwrap();
    }

    let trans = btree_trans!(&fs);
    let huge = find(&fs, RANDOM);
    trans
        .commit_do(None, CommitFlags::NO_ENOSPC, |t| {
            let mut iter = BtreeIter::uninit(t.trans());
            let mut bi = inode::peek(t, &mut iter, huge, BtreeIterFlags::INTENT)?;
            bi.bi_size = PIB;
            inode::write(t, &mut iter, &mut bi)
        })
        .unwrap();

    let small = find(&fs, SMALL);
    let bi = inode::find_by_inum(&fs, small).unwrap();
    let opts = inode_opts::get_inode(&fs, &bi);
    fs.check_set_feature(SbFeature::inline_data);
    fs.request_incompat_feature(MetadataVersion::inline_data_csum)
        .unwrap();
    trans
        .commit_do(None, CommitFlags::NO_ENOSPC, |t| {
            let start = spos(small.inum, 0, u32::MAX);
            let mut iter = BtreeIter::new(t, Btree::extents, start, BtreeIterFlags::INTENT);
            let old = iter.peek_slot(t)?.expect("the file's extent");
            let (end, size) = (old.k.p, old.k.size);
            let bytes = BkeyType::inline_data_v2.min_val_size() + SMALL_DATA.len();
            let u64s = bytes.div_ceil(size_of::<u64>());
            let mut new = t.bkey_alloc_init::<InlineDataV2>(u64s, end)?;
            new.k_mut().size = size;
            let inline = InlineDataMut::of(new.as_s()).expect("inline data");
            inline.data[..SMALL_DATA.len()].copy_from_slice(SMALL_DATA);
            let csum = InlineDataCsum::new(&fs, &opts, inline.data);
            *inline.csum.expect("its own checksum") = csum;
            t.update(&iter, new, UpdateTriggerFlags::empty())
        })
        .unwrap();
    drop(trans);
    fs.exit().unwrap();
}

/// The second of the nodes that have the extents of [`CUT`], whose inode is @inum, is lost: what it had is
/// unknown and no more, also when read in steps of 4 KiB, one of which ends where the node begins.
fn check_second(w: &Written) {
    let (path, bytes, nodes) = (&w.path, &w.bytes, &w.nodes);
    let (inum, want) = (w.inum(CUT), &w.cut());
    let mut parts: Vec<(Range<u64>, u64)> = Vec::new();
    for node in leaves(nodes, Btree::extents) {
        let of = node.bsets.iter().flat_map(|bset| keys(bytes, node, *bset));
        let of: Vec<Range<u64>> = of
            .filter(|(_, key)| key.p.inode == inum && key.size > 0)
            .map(|(_, key)| key.p.offset - u64::from(key.size)..key.p.offset)
            .collect();
        let start = of.iter().map(|at| at.start).min();
        let end = of.iter().map(|at| at.end).max();
        if let (Some(start), Some(end)) = (start, end) {
            let sector = SECTOR as u64;
            parts.push((start * sector..end * sector, node.at as u64));
        }
    }
    parts.sort_by_key(|(at, _)| at.start);
    assert!(parts.len() > 1, "{CUT} is in one node: more pieces needed");
    let (lost, at) = parts[1].clone();
    let mut open = Open::new(path, unreadable(std::slice::from_ref(&(at..at + 1))));
    let gaps = open.check("the second node", CUT, want);
    assert_eq!(gaps.unknown.as_slice(), std::slice::from_ref(&lost));
    assert!(gaps.lost.as_slice().is_empty(), "{gaps:?}");
    let id = open.find(CUT);
    for edge in [lost.start, lost.end] {
        let near = edge.saturating_sub(MIB / 4)..(edge + MIB / 4).min(want.len() as u64);
        let mut gaps = Gaps::default();
        let whole = open.rescue(id, near.clone(), &mut gaps);
        let (steps, step_gaps) = open.backwards(id, near.clone(), PIECE_BYTES);
        assert!(steps == whole && step_gaps == gaps, "{near:?}");
    }
    open.close();
    // Its checksum alone wrong: that speaks against the file, though the node before it is right.
    let open = Open::patched(path, vec![(at, vec![bytes[at as usize] ^ 1])]);
    assert_eq!(open.doubt(CUT), Some(DoubtKind::Unverified));
    open.close();
    let of = parts.len();
    println!("rescue: the second of {of} nodes of a file: ok: {lost:?} unknown");
}

/// The keys of [`EMPTY`], whose inode is @inum, marked: their shared data was once not found. It is unknown,
/// [`ODD`] has the same data and is whole.
fn check_doubted(w: &Written) {
    let (path, bytes, nodes) = (&w.path, &w.bytes, &w.nodes);
    let (inum, want) = (w.inum(EMPTY), &w.odd());
    let mut marked: Vec<Patch> = Vec::new();
    for node in leaves(nodes, Btree::extents) {
        for &(from, to) in &node.bsets {
            let mut bset = bytes[from..to].to_vec();
            let mut any = false;
            for (at, key) in keys(bytes, node, (from, to)) {
                if key.p.inode == inum && u32::from(key.type_) == BkeyType::reflink_p.0 {
                    // The value is the last 16 bytes; the mark is the lowest bit of its eighth.
                    bset[at.end - 16 + 7 - from] |= 1;
                    any = true;
                }
            }
            if any {
                let made = summed(&bset, from == node.at, from - node.at).unwrap();
                marked.push((from as u64, made));
            }
        }
    }
    assert!(!marked.is_empty(), "no pointer to shared data");
    let mut open = Open::patched(path, marked);
    let gaps = open.check("shared data marked", EMPTY, want);
    assert_eq!(gaps.unknown.bytes(), ODD_SIZE, "{gaps:?}");
    assert!(gaps.lost.as_slice().is_empty(), "{gaps:?}");
    // Nobody asked for a doubt of it: the rescue itself says that data is wrong.
    let damage = open.vol.damage();
    let mut found = damage.signs(Origin::Found);
    assert!(found.any(|sign| *sign == Sign::WrongData), "{damage:?}");
    assert!(open.check("beside it", ODD, want).is_empty());
    open.close();
    println!("rescue: shared data marked as not found: ok: {ODD_SIZE} bytes unknown");
}

/// What is in [`SMALL`] (scripts/make-test-image.sh).
const SMALL_DATA: &[u8] = b"Hello from androidbcachefs.\n";

/// The image that [`writer`] made.
struct Written {
    smoke: Image,
    path: PathBuf,
    bytes: Vec<u8>,
    nodes: Vec<Node>,
}

impl Written {
    fn dir() -> PathBuf {
        images().join("rescue")
    }

    fn path() -> PathBuf {
        Written::dir().join("written.img")
    }

    /// A copy of the smoke image, written to by a child: whether that went well.
    fn make() -> bool {
        std::fs::create_dir_all(Written::dir()).unwrap();
        std::fs::copy(smoke().path, Written::path()).unwrap();
        child(WRITER_ENV, Written::path().as_os_str())
    }

    fn new() -> Written {
        let path = Written::path();
        let bytes = std::fs::read(&path).unwrap();
        let nodes = nodes_read(&path, &bytes, &[LARGE, EMPTY, ODD, SMALL, CUT]);
        Written {
            smoke: smoke(),
            path,
            bytes,
            nodes,
        }
    }

    fn inum(&self, path: &str) -> u64 {
        let open = Open::new(&self.path, Faults::default());
        let inum = open.find(path).inum;
        open.close();
        inum
    }

    /// What [`ODD`] and [`EMPTY`] hold.
    fn odd(&self) -> Vec<u8> {
        self.smoke.file(ODD)
    }

    /// What [`CUT`] holds.
    fn cut(&self) -> Vec<u8> {
        self.odd()[..PIECE_BYTES as usize].repeat(PIECES as usize)
    }

    /// What [`LARGE`] holds.
    fn sparse(&self) -> Vec<u8> {
        let large = self.smoke.file(LARGE);
        let (before, after) = large.split_at(MIB as usize);
        [before, &vec![0; MIB as usize], after].concat()
    }
}

/// The files that [`writer`] makes, undamaged.
fn check_written(w: &Written) {
    let mut open = Open::new(&w.path, Faults::default());
    for (file, want) in [
        (LARGE, &w.sparse()[..]),
        (ODD, &w.odd()[..]),
        (EMPTY, &w.odd()[..]),
        (SMALL, SMALL_DATA),
        (CUT, &w.cut()[..]),
    ] {
        let gaps = open.check("written", file, want);
        assert!(gaps.is_empty(), "{file}: {gaps:?}");
        assert_eq!(open.missing(file), Some(0), "{file}");
    }
    println!("rescue: written: ok: a hole, shared data and data in the btree are no gaps");

    let huge = open.find(RANDOM);
    let mut gaps = Gaps::default();
    assert!(open.rescue(huge, 0..MIB, &mut gaps) == w.smoke.file(RANDOM));
    for (range, len) in [
        (PIB / 2 + 1..PIB / 2 + 3 * MIB, 3 * MIB - 1),
        (PIB - 100..PIB + 100, 100),
        (PIB..PIB + 100, 0),
        (u64::MAX - 100..u64::MAX, 0),
    ] {
        let read = open.rescue(huge, range.clone(), &mut gaps);
        assert_eq!(read.len() as u64, len, "{range:?}");
        assert!(read.iter().all(|b| *b == 0), "{range:?}");
    }
    assert!(gaps.is_empty(), "{gaps:?}");
    open.close();
    println!("rescue: written: ok: a file of 1 PiB");
}

/// The hole was put into the middle of an extent. Its two ends still are one piece of data with one
/// checksum, so a bad sector in it costs both; the hole between them is none.
fn check_beside_hole(w: &Written) {
    let nodes = w.smoke.nodes(&[LARGE]);
    let before = extent(&w.smoke, &nodes, w.inum(LARGE), MIB);
    let ends = [before.start..MIB, 2 * MIB..before.end + MIB];
    let ends: Vec<_> = ends.into_iter().filter(|end| !end.is_empty()).collect();
    let mut open = Open::new(&w.path, Faults::default());
    let place = open.place(LARGE, 2 * MIB);
    open.disk.set(unreadable(&[place]));
    let gaps = open.check("beside a hole", LARGE, &w.sparse());
    assert_eq!(gaps.lost.as_slice(), ends);
    assert!(gaps.unknown.as_slice().is_empty(), "{gaps:?}");
    open.close();
    println!("rescue: beside a hole: ok: both ends of the extent lost, not the hole: {ends:?}");
}

/// The shared data is gone from the reflink btree, the files still point to it.
fn check_shared_gone(w: &Written) {
    let gone: Vec<Patch> = leaves(&w.nodes, Btree::reflink)
        .filter_map(|node| {
            let shared = |key: &Bkey| key.size > 0;
            keys_gone(&w.bytes, node, block_of(&w.bytes), shared)
        })
        .flatten()
        .collect();
    assert!(!gone.is_empty(), "no shared extent that can be taken out");
    let mut open = Open::patched(&w.path, gone);
    for file in [ODD, EMPTY] {
        let gaps = open.check("shared data gone", file, &w.odd());
        assert_eq!(gaps.lost.bytes(), ODD_SIZE, "{file}: {gaps:?}");
        assert_eq!(open.doubt(file), Some(DoubtKind::Damaged), "{file}");
    }
    assert!(open.check("beside it", LARGE, &w.sparse()).is_empty());
    // A set of keys may have none now, which the engine puts right in memory.
    open.close_repaired();
    println!("rescue: shared data gone: ok: {ODD_SIZE} bytes lost in each file");
}

/// Nothing of the shared data can be looked up: that there was data the files' own keys say.
fn check_shared_index(w: &Written) {
    let root = leaves(&w.nodes, Btree::reflink).next().unwrap().at as u64;
    let bad = unreadable(std::slice::from_ref(&(root..root + 1)));
    let mut open = Open::new(&w.path, bad);
    let gaps = open.check("the index of shared data", EMPTY, &w.odd());
    assert_eq!(gaps.lost.bytes(), ODD_SIZE, "{gaps:?}");
    assert!(open.check("beside it", LARGE, &w.sparse()).is_empty());
    open.close_repaired();
    println!("rescue: the index of shared data on a bad sector: ok: {ODD_SIZE} bytes lost");
}

/// A byte of the data in the key, the node's checksum made again: the data's own one is wrong.
fn check_in_btree(w: &Written) {
    let flipped = leaves(&w.nodes, Btree::extents)
        .flat_map(|node| node.bsets.iter().map(move |bset| (node, *bset)))
        .find_map(|(node, (from, to))| {
            let mut keys = keys(&w.bytes, node, (from, to)).into_iter();
            let is_inline = |key: &Bkey| u32::from(key.type_) == BkeyType::inline_data_v2.0;
            let (at, _) = keys.find(|(_, key)| is_inline(key))?;
            let data = at.start + w.bytes[at.clone()].windows(5).position(|w| w == b"Hello")?;
            let mut bset = w.bytes[from..to].to_vec();
            bset[data - from] ^= 1;
            let made = summed(&bset, from == node.at, from - node.at).unwrap();
            Some((from as u64, made))
        });
    let mut open = Open::patched(&w.path, vec![flipped.expect("data in a key")]);
    let gaps = open.check("data in the btree", SMALL, SMALL_DATA);
    assert_eq!(gaps.lost.bytes(), SMALL_DATA.len() as u64, "{gaps:?}");
    open.close();
    println!("rescue: data in the btree: ok: all of it lost, its own checksum being wrong");
}

fn smoke() -> Image {
    Image::of("smoke", "smoke.img")
}

fn nochecksum() -> Image {
    Image::of("nochecksum", "nochecksum.img")
}

fn many() -> Image {
    Image::of("many", "many.img")
}

/// The images with the same tree and more, one for each way to store data.
fn kinds() -> [Image; 4] {
    [
        smoke(),
        Image::of("compressed", "compressed.img"),
        Image::of("encrypted", "clear-key.img"),
        nochecksum(),
    ]
}

fn check_all_sound() {
    for image in kinds() {
        let mut open = Open::new(&image.path, Faults::default());
        let files = check_sound(&image, &mut open, "");
        open.close();
        assert!(files > 0);
        println!("rescue: {}: ok: {files} files whole, no gap", image.what);
    }
}

fn check_all_data() {
    for image in kinds() {
        let path = match image.what {
            "compressed" | "nochecksum" => TEXT,
            _ => LARGE,
        };
        check_data(&image, path, "wrong bytes", None, |at| image.flipped(at));
        check_data(&image, path, "a bad sector", None, unreadable);
    }
    let image = nochecksum();
    let block = block_of(&image.bytes) as u64;
    check_data(&image, LARGE, "a bad sector", Some(block), unreadable);
    check_unnoticed(&image);
}

/// One part of the test, run in a process of its own: what the engine keeps after a failed one is nobody's.
enum Part {
    Of(fn()),
    /// Needs the image that [`writer`] makes.
    OfWritten(fn(&Written)),
}

const PARTS: &[(&str, Part)] = &[
    ("sound", Part::Of(check_all_sound)),
    ("data", Part::Of(check_all_data)),
    ("index", Part::Of(|| check_index(&smoke()))),
    ("root", Part::Of(|| check_root(&smoke()))),
    ("node", Part::Of(|| check_node(&many()))),
    ("middle", Part::Of(|| check_middle(&many()))),
    ("errors", Part::Of(|| check_errors(&smoke()))),
    // With a checksum the engine itself reads wrong data again, without one nobody but the reader does.
    ("turns", Part::Of(|| check_turns(&smoke(), LARGE))),
    (
        "turns-nochecksum",
        Part::Of(|| check_turns(&nochecksum(), TEXT)),
    ),
    ("written", Part::OfWritten(check_written)),
    ("beside-hole", Part::OfWritten(check_beside_hole)),
    ("second", Part::OfWritten(check_second)),
    ("doubted", Part::OfWritten(check_doubted)),
    ("shared-gone", Part::OfWritten(check_shared_gone)),
    ("shared-index", Part::OfWritten(check_shared_index)),
    ("in-btree", Part::OfWritten(check_in_btree)),
];

/// This program run again with @name set to @value: whether it ended well.
fn child(name: &str, value: &OsStr) -> bool {
    let mut again = Command::new(std::env::current_exe().unwrap());
    let status = again.env(name, value).status().unwrap();
    if !status.success() {
        println!("rescue: {name}={}: {status}", value.display());
    }
    status.success()
}

/// The parts named @only, or if that is empty all, each after the others whatever became of them: the names
/// of those that failed.
fn run(only: &[String]) -> Vec<&'static str> {
    let asked = |name: &str| only.is_empty() || only.iter().any(|o| o == name);
    let parts: Vec<_> = PARTS.iter().filter(|(name, _)| asked(name)).collect();
    let of_written = |(_, part): &&(&str, Part)| matches!(part, Part::OfWritten(_));
    let written = parts.iter().any(of_written);
    let made = written && Written::make();
    let mut failed = Vec::new();
    for (name, part) in parts {
        let ready = made || matches!(part, Part::Of(_));
        if !ready || !child(PART_ENV, OsStr::new(name)) {
            println!("rescue: part {name}: FAILED");
            failed.push(*name);
        }
    }
    if written {
        std::fs::remove_dir_all(Written::dir()).unwrap();
    }
    failed
}

fn main() -> ExitCode {
    if let Some(image) = std::env::var_os(WRITER_ENV) {
        writer(Path::new(&image));
        return ExitCode::SUCCESS;
    }
    if let Some(name) = std::env::var_os(PART_ENV) {
        init();
        let mut parts = PARTS.iter();
        match parts.find(|(part, _)| name == *part).expect("a part").1 {
            Part::Of(check) => check(),
            Part::OfWritten(check) => check(&Written::new()),
        }
        return ExitCode::SUCCESS;
    }
    if !std::env::args().any(|a| a == "--ignored" || a == "--include-ignored") {
        println!(
            "rescue: ignored: needs the images of scripts/make-test-image.sh \
             (scripts/host-smoke.sh runs it with --ignored)"
        );
        return ExitCode::SUCCESS;
    }
    let names = std::env::args().skip(1).filter(|a| !a.starts_with('-'));
    let only: Vec<String> = names.collect();
    let known = |name: &String| PARTS.iter().any(|(part, _)| part == name);
    if let Some(name) = only.iter().find(|name| !known(name)) {
        let parts: Vec<_> = PARTS.iter().map(|(part, _)| *part).collect();
        println!("rescue: no part {name}, only {}", parts.join(", "));
        return ExitCode::FAILURE;
    }
    let failed = run(&only);
    if !failed.is_empty() {
        println!("rescue: FAILED: {}", failed.join(", "));
        return ExitCode::FAILURE;
    }
    if only.is_empty() {
        println!("rescue: passed");
    } else {
        println!("rescue: passed, but only {}", only.join(", "));
    }
    ExitCode::SUCCESS
}
