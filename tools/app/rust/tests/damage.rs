// SPDX-License-Identifier: GPL-2.0-only
//! Damaged btree nodes and failed reads, and whether the app's calls say so (`api::damage`,
//! docs/gaps.md G38). The undamaged images of scripts/make-test-image.sh, one that was never shut
//! down among them, show nothing; one that says it has errors shows damage recorded; one unplugged
//! mid-walk says that reads failed.
//!
//! Then cases, each a walk whose every answer, a listing or a piece of a file, is compared with the
//! undamaged image's, and if it differs the state is asked at once:
//! - one bit flipped in a node of the dirents, inodes and extents btrees, on a disk whose superblock
//!   says every kind of error happened before (its history, no damage), the nodes found by their
//!   magic among the reads of an undamaged walk: in the smoke image, and in the nodes the walk of
//!   the many image reads last. A wrong answer needs the damage known by then;
//! - the same after a read of file data failed, the flip in a node's last bset, which is then
//!   missing. As above: the failed read does not explain it;
//! - each such node of the unclean image unreadable, for good and the first time only. A wrong
//!   answer needs the failed read known by then, and the sound disk is never called damaged;
//! - the same with the place of the newest flush in its journal, without which an older state is read.
//!
//! A file that cannot be trusted is not opened (plan-damage D2), so no case gives out a file with
//! wrong bytes, or one the undamaged image does not have. What a second child reads of the same case
//! below the app, where nobody asks, tells how many files held back were wrong, failing or right.
//! Each reason to hold back is also made by itself: the checksum alone of a node wrong, for each btree
//! on the way to a file and its inner nodes (cannot be verified); an extent gone under a right checksum
//! (damaged); an unreadable node (unread). On every undamaged image each file and folder is
//! trusted, asked without opening it. A btree root recorded as another's is noticed (G37, E11).
//!
//! The unclean image is also read with that newest flush half written, as an unplugged stick has it:
//! no damage, and every answer as if it had never been written.
//!
//! That another call failed, or that it is known later, does not count. A wrong answer before a
//! time limit is judged like any other.
//! Flips whose node checksum was made again are counted and printed, not judged: such a node is
//! what the disk says, and the engine can only refuse keys that make no sense.
//!
//! Each case runs in a child process, with a time limit: a damaged child pointer can keep a walk
//! busy for ever (docs/gaps.md G37, E9). A case that reaches it is counted apart, never as passed.
//! The flips are pseudo-random from a fixed seed: the same for the same image.
//!
//! Ignored unless run with `--ignored`, as it needs the images: scripts/host-smoke.sh makes them
//! and runs this with `ABFS_APP_IMAGES` set to their directory. `ABFS_SOUND_IMAGES` may name
//! more undamaged images, of other writers.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::CString;
use std::fmt::Write as _;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, ExitCode, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use abfs_app::api;
use abfs_app::error::Kind;
use abfs_app::mime;
use abfs_app::rows::Value;
use abfs_block_source::FileSource;
use abfs_fs_read::{
    Damage, DoubtKind, Kind as Ino, NamedSource, Origin, Sign, State, SubvolInum, Volume,
};
use bcachefs_kernel::data::checksum::csum_vstruct;
use bcachefs_kernel::data_structures::enum_array::ArrayEnum;
use bcachefs_kernel::format::{
    Btree, BtreeNodeEntry, BtreeNodeFirstEntry, Csum, Jset, JsetEntryType, Sb, SbFeatures,
    SbFieldClean, SbFieldType, SbHead,
};
use bcachefs_kernel::os::block_source::{BlockSource, IoCause, SourceError};
use bcachefs_kernel::sb::errors_format::SbErrorId;
use bcachefs_kernel::util::vstructs::{Unvalidated, cast_plain};

/// Set for a child process: the image it runs cases on.
const CHILD_ENV: &str = "ABFS_DAMAGE_CHILD";
/// The same, for the child that reads below the app.
const RAW_ENV: &str = "ABFS_DAMAGE_RAW_CHILD";
/// Directories of further undamaged images, separated by colons: NAME/NAME.img, made from NAME/tree.
const SOUND_ENV: &str = "ABFS_SOUND_IMAGES";
/// What a child's lines for the parent start with; the engine writes to stdout too.
const TO_PARENT: &str = "damage-child:";

/// The longest a case may take. A walk of the many image, the largest, takes a small part of it.
const CASE_LIMIT: Duration = Duration::from_secs(30);
/// The longest a child may take to start and walk the undamaged image.
const START_LIMIT: Duration = Duration::from_secs(120);

/// The btrees whose damage changes what a listing or a file says.
const BTREES: [Btree; 3] = [Btree::dirents, Btree::inodes, Btree::extents];
/// Flips in the smoke image's nodes of each btree, and those with the checksum made again.
const SMOKE_FLIPS: usize = 40;
const SMOKE_REMADE: usize = 20;
/// The nodes of each btree the walk of the many image reads last, and the flips in each.
const LATE_NODES: usize = 2;
const LATE_FLIPS: usize = 2;
/// The nodes of the many image's dirents whose last bset is lost.
const LOST_BSETS: usize = 2;
/// The errno a failed read gives: EIO.
const READ_ERROR: i32 = 5;

const SB_AT: usize = 4096;
/// Where a superblock has its length, a private field.
const SB_U64S: usize = 124;
/// When the errors of a history happened: in 2023.
const HISTORY_TIME: u128 = 1_700_000_000;
const SECTOR: usize = 512;
const READ_SIZE: usize = 128 * 1024;
/// Longer than any file of the images whose cases are compared.
const RAW_FILE_MAX: u64 = 16 << 20;
/// Bytes put over an image's at an offset.
type Patch = (u64, Vec<u8>);

/// What is wrong with an image as a source gives it.
#[derive(Debug, Clone, Default)]
struct Faults {
    patches: Vec<Patch>,
    /// Offsets that cannot be read: a read over one fails.
    bad: Vec<u64>,
    /// The same, but only the first such read fails.
    bad_once: Vec<u64>,
}

/// An image file with @faults, its reads kept, gone from read @gone_after on. The file is never
/// changed.
struct Overlay {
    image: FileSource,
    faults: Faults,
    /// The offsets of `bad_once` that have failed.
    failed: Mutex<BTreeSet<u64>>,
    reads: Arc<Mutex<Vec<u64>>>,
    gone_after: Option<usize>,
    gone: AtomicBool,
}

impl BlockSource for Overlay {
    fn size(&self) -> u64 {
        self.image.size()
    }

    fn logical_block_size(&self) -> u32 {
        self.image.logical_block_size()
    }

    fn read_at(&self, offset: u64, buf: &mut [u8]) -> Result<(), SourceError> {
        let n = {
            let mut reads = self.reads.lock().unwrap();
            reads.push(offset);
            reads.len()
        };
        if self.gone_after.is_some_and(|after| n > after) {
            self.gone.store(true, Ordering::Relaxed);
        }
        if self.gone.load(Ordering::Relaxed) {
            return Err(SourceError::Gone);
        }
        let range = offset..offset + buf.len() as u64;
        let bad = self.faults.bad.iter().any(|at| range.contains(at));
        let mut failed = self.failed.lock().unwrap();
        let mut once = self.faults.bad_once.iter();
        if bad || once.any(|at| range.contains(at) && failed.insert(*at)) {
            return Err(SourceError::Io(IoCause::Os(READ_ERROR)));
        }
        drop(failed);
        self.image.read_at(offset, buf)?;
        for (at, bytes) in &self.faults.patches {
            let from = (*at).max(offset);
            let to = (at + bytes.len() as u64).min(offset + buf.len() as u64);
            if from < to {
                buf[(from - offset) as usize..(to - offset) as usize]
                    .copy_from_slice(&bytes[(from - at) as usize..(to - at) as usize]);
            }
        }
        Ok(())
    }
}

/// What a walk saw: each directory's rows and each file's bytes, by path.
#[derive(Default, PartialEq)]
struct Tree {
    dirs: BTreeMap<String, Vec<String>>,
    files: BTreeMap<String, Vec<u8>>,
}

struct Walk<'a> {
    root: String,
    base: Option<&'a Tree>,
    tree: Tree,
    /// The directories above, by id: a symlink, or damage, may lead back into one.
    above: Vec<String>,
    /// The lowest state a wrong answer was given at.
    lowest: Option<State>,
    errors: Vec<String>,
    /// The files not opened because they cannot be trusted, and the kind of the refusal.
    held: Vec<(String, Kind)>,
    /// A file whose wrong bytes were given out, or that the undamaged image does not have.
    wrong_file: Option<String>,
}

/// The kinds a file that cannot be trusted is refused with.
const HELD: [Kind; 3] = [Kind::Damaged, Kind::Unverified, Kind::Unread];

impl Walk<'_> {
    /// @what is wrong: the parent is told when the state is lower than at any wrong answer before.
    fn wrong(&mut self, what: &str) {
        let state = damage(&self.root).state();
        if self.lowest.is_none_or(|lowest| state < lowest) {
            self.lowest = Some(state);
            tell(WRONG, state, what);
        }
    }

    fn dir(&mut self, id: String, path: &str) {
        if self.above.contains(&id) {
            return;
        }
        self.sound(&id, path);
        let table = match api::children(id.clone(), None) {
            Ok(table) => table,
            Err(e) => return self.errors.push(format!("{path}/: {e}")),
        };
        let column = |name: &str| table.columns.iter().position(|c| c == name).unwrap();
        let (doc, name, kind) = (
            column("document_id"),
            column("_display_name"),
            column("mime_type"),
        );
        let text = |v: &Value| match v {
            Value::Str(s) => s.clone(),
            v => panic!("{path}: {v:?}"),
        };
        let rows: Vec<String> = table.rows.iter().map(|r| format!("{r:?}")).collect();
        if let Some(base) = self.base.and_then(|b| b.dirs.get(path))
            && *base != rows
        {
            let missing = base.iter().filter(|r| !rows.contains(r)).count();
            self.wrong(&format!(
                "{path}/: {missing} of {} rows missing or changed, {} rows",
                base.len(),
                rows.len()
            ));
        }
        self.tree.dirs.insert(path.to_string(), rows);
        self.above.push(id);
        for row in &table.rows {
            let below = format!("{path}/{}", text(&row[name]));
            if text(&row[kind]) == mime::DIR {
                self.dir(text(&row[doc]), &below);
            } else {
                self.file(text(&row[doc]), &below);
            }
        }
        self.above.pop();
    }

    /// On an undamaged image the document @id at @path can be trusted, asked without opening it.
    fn sound(&mut self, id: &str, path: &str) {
        if self.base.is_none()
            && let doubt @ (Ok(Some(_)) | Err(_)) = api::doubt(id.to_string())
        {
            self.errors.push(format!("{path}: {doubt:?}"));
        }
    }

    /// The file read to its end, or to the first piece that is wrong.
    fn file(&mut self, id: String, path: &str) {
        self.sound(&id, path);
        let base = self.base.and_then(|b| b.files.get(path));
        let mut data = Vec::new();
        let opened = match api::open(id, "r") {
            Ok(opened) => opened,
            Err(e) if self.base.is_some() && HELD.contains(&e.kind) => {
                return self.held.push((path.to_string(), e.kind));
            }
            Err(e) => return self.errors.push(format!("{path}: {e}")),
        };
        if self.base.is_some() && base.is_none() {
            self.wrong_file
                .get_or_insert(format!("{path}: not in the undamaged image"));
        }
        loop {
            let at = data.len();
            let piece = match api::read(opened.handle, at as u64, READ_SIZE) {
                Ok(piece) => piece,
                Err(e) => {
                    self.errors.push(format!("{path}: {e}"));
                    break;
                }
            };
            if let Some(base) = base {
                let want = &base[at..base.len().min(at + READ_SIZE)];
                if piece != want {
                    let zeroes = piece.iter().filter(|b| **b == 0).count();
                    let what = format!(
                        "{path}: {} bytes at {at}, {zeroes} of them zero, not the {} there",
                        piece.len(),
                        want.len()
                    );
                    self.wrong(&what);
                    self.wrong_file.get_or_insert(what);
                    break;
                }
            }
            if piece.is_empty() {
                break;
            }
            data.extend_from_slice(&piece);
        }
        // A closed handle is the registry's own affair; its failure is a bug here.
        api::release(opened.handle).unwrap();
        self.tree.files.insert(path.to_string(), data);
    }
}

fn damage(root: &str) -> Damage {
    api::damage(root.to_string()).unwrap_or_else(|e| panic!("{e}"))
}

/// A walk's outcome and what was known of the damage before the close.
struct Seen {
    tree: Tree,
    errors: Vec<String>,
    held: Vec<(String, Kind)>,
    wrong_file: Option<String>,
    damage: Damage,
}

/// @image with @faults, as a device.
fn overlay(
    image: &Path,
    faults: Faults,
    gone_after: Option<usize>,
    reads: &Arc<Mutex<Vec<u64>>>,
) -> NamedSource {
    let source = Overlay {
        image: FileSource::open(image).unwrap(),
        faults,
        failed: Mutex::default(),
        reads: Arc::clone(reads),
        gone_after,
        gone: AtomicBool::new(false),
    };
    NamedSource {
        name: CString::new("damage.img").unwrap(),
        source: Arc::new(source),
    }
}

/// The image opened with @faults and walked, compared with @base. Err: it does not open.
fn walk(
    image: &Path,
    faults: Faults,
    gone_after: Option<usize>,
    reads: &Arc<Mutex<Vec<u64>>>,
    base: Option<&Tree>,
) -> Result<Seen, String> {
    let dev = overlay(image, faults, gone_after, reads);
    let root = api::open_source(dev, "damage".into()).map_err(|e| e.to_string())?;
    let mut walk = Walk {
        root: root.clone(),
        base,
        tree: Tree::default(),
        above: Vec::new(),
        lowest: None,
        errors: Vec::new(),
        held: Vec::new(),
        wrong_file: None,
    };
    walk.dir(format!("{root}:1:4096"), "");
    let damage = damage(&root);
    api::close(root).unwrap_or_else(|e| panic!("{e}"));
    Ok(Seen {
        tree: walk.tree,
        errors: walk.errors,
        held: walk.held,
        wrong_file: walk.wrong_file,
        damage,
    })
}

/// Every directory and regular file of @dir on this computer is in @tree with its bytes.
fn check_tree(name: &str, tree: &Tree, dir: &Path, path: &str) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let entry = entry.unwrap();
        let below = format!("{path}/{}", entry.file_name().to_str().unwrap());
        let kind = entry.file_type().unwrap();
        if kind.is_dir() {
            assert!(tree.dirs.contains_key(&below), "{name}: {below}/ not read");
            check_tree(name, tree, &entry.path(), &below);
        } else if kind.is_file() {
            let want = std::fs::read(entry.path()).unwrap();
            assert!(tree.files.get(&below) == Some(&want), "{name}: {below}");
        }
    }
}

/// A walk with nothing damaged, @patches among it: no error, the tree of @source, no sign of
/// damage. Its tree, and the offsets of the reads.
fn undamaged(name: &str, image: &Path, patches: Vec<Patch>, source: &Path) -> (Tree, Vec<u64>) {
    let reads = Arc::default();
    let faults = Faults {
        patches,
        ..Faults::default()
    };
    let seen = walk(image, faults, None, &reads, None).unwrap_or_else(|e| panic!("{name}: {e}"));
    assert!(seen.errors.is_empty(), "{name}: {:?}", seen.errors);
    check_tree(name, &seen.tree, source, "");
    assert_eq!(seen.damage, Damage::default(), "{name}: undamaged");
    println!(
        "damage: {name}: ok: undamaged, {} files, no damage shown",
        seen.tree.files.len()
    );
    let reads = std::mem::take(&mut *reads.lock().unwrap());
    (seen.tree, reads)
}

/// The unclean image, a filesystem whose writer was killed: not damaged. What is in it is in
/// @source. A file is as its writer left it at some commit (bcachefs-tools/src/copy_fs.rs): it
/// writes whole blocks, the last one filled up with zeroes, each write extends the size to its own
/// end, and the file's real size comes last. So it has its real size, or ends with a block.
/// Returns the offsets of the walk's reads.
fn check_unclean(image: &Path, source: &Path) -> Vec<u64> {
    let bytes = std::fs::read(image).unwrap();
    let sb = cast_plain::<SbHead>(&bytes[SB_AT..]).unwrap();
    assert!(!sb.clean(), "unclean: its superblock says clean");
    let block = usize::from(sb.block_size.get()) * SECTOR;
    let reads = Arc::default();
    let seen = walk(image, Faults::default(), None, &reads, None)
        .unwrap_or_else(|e| panic!("unclean: {e}"));
    assert!(seen.errors.is_empty(), "unclean: {:?}", seen.errors);
    assert_eq!(seen.damage, Damage::default(), "unclean: undamaged");
    assert!(!seen.tree.files.is_empty(), "unclean: no file in it");
    let mut unfinished = 0;
    for (path, data) in &seen.tree.files {
        let mut want =
            std::fs::read(source.join(&path[1..])).unwrap_or_else(|e| panic!("{path}: {e}"));
        if data.len() != want.len() {
            unfinished += 1;
            want.resize(want.len().next_multiple_of(block), 0);
            assert!(
                data.len().is_multiple_of(block),
                "unclean: {path}: {} bytes, no size its writer gave it",
                data.len()
            );
            want.truncate(data.len());
        }
        assert!(want == *data, "unclean: {path}");
    }
    println!(
        "damage: unclean: ok: undamaged, {} files, {unfinished} of them unfinished, no damage shown",
        seen.tree.files.len()
    );
    std::mem::take(&mut *reads.lock().unwrap())
}

/// An entry of the journal: where, and how long.
struct Entry {
    seq: u64,
    flush: bool,
    at: usize,
    len: usize,
}

/// The entries of @image's journal by their number, found by the filesystem's journal magic.
fn journal(image: &[u8]) -> Vec<Entry> {
    let magic = cast_plain::<SbHead>(&image[SB_AT..]).unwrap().jset_magic();
    let mut entries: Vec<Entry> = (0..image.len())
        .step_by(SECTOR)
        .filter_map(|at| {
            let jset = Jset::<Unvalidated>::from_bytes(&image[at..]).ok()?;
            (jset.magic.get() == magic).then(|| Entry {
                seq: jset.seq.get(),
                flush: !jset.no_flush(),
                at,
                len: size_of_val(jset),
            })
        })
        .collect();
    entries.sort_by_key(|e| e.seq);
    entries
}

/// The unclean @image with the newest flush of its journal half written, and nothing after it: the
/// answers are those of the image without that entry, and nothing says damage.
fn check_torn(image: &Path, journal: &[Entry]) {
    let newest = journal.iter().rposition(|e| e.flush).unwrap();
    let gone = |e: &Entry| (e.at as u64, vec![0; e.len]);
    let read = |what: &str, last: Patch| {
        let mut patches: Vec<Patch> = journal[newest + 1..].iter().map(gone).collect();
        patches.push(last);
        let faults = Faults {
            patches,
            ..Faults::default()
        };
        let seen = walk(image, faults, None, &Arc::default(), None)
            .unwrap_or_else(|e| panic!("unclean, newest flush {what}: {e}"));
        assert!(seen.errors.is_empty(), "{what}: {:?}", seen.errors);
        assert_eq!(seen.damage, Damage::default(), "newest flush {what}");
        seen.tree
    };
    let newest = &journal[newest];
    let never = read("never written", gone(newest));
    // From a sector on: a device writes whole ones.
    let half = (newest.len / 2).next_multiple_of(SECTOR);
    assert!(half < newest.len, "an entry of {} bytes", newest.len);
    let rest = ((newest.at + half) as u64, vec![0; newest.len - half]);
    assert!(
        read("half written", rest) == never,
        "unclean: the newest flush half written: not the answers without it"
    );
    println!(
        "damage: unclean, newest flush half written: ok: {} files as without it, no damage shown",
        never.files.len()
    );
}

/// A superblock that says each kind of error happened once: the errors_v2 section, which a new
/// filesystem has empty, filled.
fn with_history(sb: &mut Vec<u8>) {
    let word = |b: &[u8], at: usize| u32::from_le_bytes(b[at..at + 4].try_into().unwrap());
    let put = |b: &mut [u8], at: usize, n: u32| b[at..at + 4].copy_from_slice(&n.to_le_bytes());
    // A section begins with its length in u64s, then its type.
    let mut at = size_of::<SbHead>();
    while word(sb, at + 4) != SbFieldType::errors_v2.0 {
        at += word(sb, at) as usize * size_of::<u64>();
    }
    assert_eq!(word(sb, at), 1, "it has a history");
    // An entry: 16 bits the kind, 32 the count, 40 the last time, 40 the first.
    let entries: Vec<u8> = (0..SbErrorId::ALL.len() as u128)
        .flat_map(|id| (id | 1 << 16 | HISTORY_TIME << 48 | HISTORY_TIME << 88).to_le_bytes())
        .collect();
    let more = (entries.len() / size_of::<u64>()) as u32;
    put(sb, at, 1 + more);
    // The superblock's own length, `u64s`.
    let u64s = word(sb, SB_U64S);
    put(sb, SB_U64S, u64s + more);
    let after = at + size_of::<u64>();
    sb.splice(after..after, entries);
}

/// @image's superblocks with @change made and their checksums made again, as patches.
fn superblocks(image: &[u8], change: impl Fn(&mut Sb<Unvalidated>)) -> Vec<Patch> {
    superblocks_with(image, |_| (), change)
}

/// The same, with @grow first, which may insert whole sections' bytes.
fn superblocks_with(
    image: &[u8],
    grow: impl Fn(&mut Vec<u8>),
    change: impl Fn(&mut Sb<Unvalidated>),
) -> Vec<Patch> {
    let layout = &cast_plain::<SbHead>(&image[SB_AT..]).unwrap().layout;
    layout.sb_offset[..layout.nr_superblocks.into()]
        .iter()
        .map(|at| {
            let at = at.get() as usize * SECTOR;
            let len = size_of_val(Sb::<Unvalidated>::from_bytes(&image[at..]).unwrap());
            let mut grown = image[at..at + len].to_vec();
            grow(&mut grown);
            let len = grown.len();
            // The engine's types want their alignment, which a Vec<u8> does not promise.
            let mut room = vec![0u64; len.div_ceil(size_of::<u64>())];
            let bytes = bcachefs_kernel::util::vstructs::plain_bytes_mut(&mut room[..]);
            bytes[..len].copy_from_slice(&grown);
            let sb = Sb::<Unvalidated>::from_bytes_mut(bytes).unwrap();
            change(sb);
            sb.csum = sb.checksum();
            (at as u64, bytes[..len].to_vec())
        })
        .collect()
}

/// A btree node an undamaged walk read: where, whose, and the byte ranges of its bsets, each from
/// its checksum on.
struct Node {
    at: usize,
    btree: Btree,
    level: u8,
    /// The number of the walk's read that first read it.
    read: usize,
    bsets: Vec<(usize, usize)>,
}

/// The nodes among @reads, the offsets a walk of @image read, by the filesystem's node magic.
fn nodes(image: &[u8], reads: &[u64]) -> Vec<Node> {
    let sb = cast_plain::<SbHead>(&image[SB_AT..]).unwrap();
    let (magic, block) = (sb.bset_magic(), usize::from(sb.block_size.get()) * SECTOR);
    let mut found: Vec<Node> = Vec::new();
    for (read, &at) in reads.iter().enumerate() {
        let at = at as usize;
        let Ok(node) = BtreeNodeFirstEntry::<Unvalidated>::from_bytes(&image[at..]) else {
            continue;
        };
        if node.magic.get() != magic || found.iter().any(|n| n.at == at) {
            continue;
        }
        let mut end = at + size_of_val(node);
        let mut bsets = vec![(at, end)];
        loop {
            let next = at + (end - at).next_multiple_of(block);
            match image
                .get(next..)
                .map(BtreeNodeEntry::<Unvalidated>::from_bytes)
            {
                Some(Ok(e)) if e.keys.seq == node.keys.seq => {
                    end = next + size_of_val(e);
                    bsets.push((next, end));
                }
                _ => break,
            }
        }
        found.push(Node {
            at,
            btree: node.btree_id(),
            level: node.level(),
            read,
            bsets,
        });
    }
    found
}

/// Pseudo-random numbers from a fixed seed (splitmix64).
struct Rng(u64);

impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) % n as u64) as usize
    }
}

struct Case {
    what: String,
    faults: Faults,
}

impl Case {
    fn patched(what: String, patches: Vec<Patch>) -> Case {
        Case {
            what,
            faults: Faults {
                patches,
                ..Faults::default()
            },
        }
    }
}

/// One bit of @node of @image flipped.
fn flip(rng: &mut Rng, image: &[u8], node: &Node) -> Case {
    let (from, to) = node.bsets[rng.below(node.bsets.len())];
    let at = from + rng.below(to - from);
    let bit = rng.below(8);
    Case::patched(
        format!(
            "{} node at {}, byte {}, bit {bit}",
            name(node),
            node.at,
            at - node.at
        ),
        vec![(at as u64, vec![image[at] ^ 1 << bit])],
    )
}

/// The last bset of @node of @image gone for the engine, a bit of its sequence number flipped, and
/// before the node is met a read of file data that fails: the last of @reads before it that is
/// read once and is none of @nodes. None if the node has one bset.
fn bset_lost(image: &[u8], reads: &[u64], nodes: &[Node], node: &Node) -> Option<Case> {
    let [_, .., (last, _)] = node.bsets[..] else {
        return None;
    };
    let data = reads[..node.read].iter().rev().find(|&at| {
        !nodes.iter().any(|n| n.at as u64 == *at) && reads.iter().filter(|r| *r == at).count() == 1
    })?;
    // A bset begins with its sequence number, after the checksum.
    let at = last + size_of::<Csum>();
    let mut case = Case::patched(
        format!(
            "read at {data} fails, {} node at {}, byte {}, bit 0",
            name(node),
            node.at,
            at - node.at
        ),
        vec![(at as u64, vec![image[at] ^ 1])],
    );
    case.faults.bad.push(*data);
    Some(case)
}

/// [`unreadable`], for @node.
fn unreadable_node(node: &Node) -> [Case; 2] {
    let what = format!("{} node at {}, level {}", name(node), node.at, node.level);
    unreadable(&what, node.at)
}

/// @what, at @at, cannot be read: at all, or the first time.
fn unreadable(what: &str, at: usize) -> [Case; 2] {
    let at = at as u64;
    [(vec![at], vec![], "ever"), (vec![], vec![at], "once")].map(|(bad, bad_once, when)| Case {
        what: format!("{what}, unreadable {when}"),
        faults: Faults {
            bad,
            bad_once,
            ..Faults::default()
        },
    })
}

/// The bset @bytes of a node, its first or not, its checksum made again, as long as it says it is;
/// None if it says nothing that can be summed: a length past @bytes, a checksum type that needs a
/// key.
fn summed(bytes: &[u8], first: bool, offset: usize) -> Option<Vec<u8>> {
    let mut room = vec![0u64; bytes.len().div_ceil(size_of::<u64>())];
    let aligned = bcachefs_kernel::util::vstructs::plain_bytes_mut(&mut room[..]);
    aligned[..bytes.len()].copy_from_slice(bytes);
    let aligned = &aligned[..bytes.len()];
    let offset = offset as u32;
    let (csum, len) = if first {
        let n = BtreeNodeFirstEntry::<Unvalidated>::from_bytes(aligned).ok()?;
        let kind = n.keys.csum_type();
        let csum =
            (!kind.is_encryption()).then(|| csum_vstruct(None, kind, n.keys.nonce(offset), n));
        (csum?, size_of_val(n))
    } else {
        let n = BtreeNodeEntry::<Unvalidated>::from_bytes(aligned).ok()?;
        let kind = n.keys.csum_type();
        let csum =
            (!kind.is_encryption()).then(|| csum_vstruct(None, kind, n.keys.nonce(offset), n));
        (csum?, size_of_val(n))
    };
    let mut out = [csum.lo.get().to_le_bytes(), csum.hi.get().to_le_bytes()].concat();
    out.extend_from_slice(&bytes[size_of::<Csum>()..len]);
    Some(out)
}

/// [`flip`] past the checksum, and the checksum of its bset made again.
fn remade(rng: &mut Rng, image: &[u8], node: &Node) -> Case {
    loop {
        let (from, to) = node.bsets[rng.below(node.bsets.len())];
        let at = from + size_of::<Csum>() + rng.below(to - from - size_of::<Csum>());
        let bit = rng.below(8);
        let mut bytes = image[from..to].to_vec();
        bytes[at - from] ^= 1 << bit;
        // A flip in the bset's length leaves nothing to sum, one to an encryption type no key:
        // another is drawn.
        let made = summed(&bytes, from == node.at, from - node.at);
        let Some(made) = made.filter(|made| made.len() == bytes.len()) else {
            continue;
        };
        return Case::patched(
            format!(
                "{} node at {}, byte {}, bit {bit}, checksum made again",
                name(node),
                node.at,
                at - node.at
            ),
            vec![(from as u64, made)],
        );
    }
}

/// The checksum of @node's first bset wrong and nothing else: every key is what was written, and
/// the engine cannot know.
fn csum_only(image: &[u8], node: &Node) -> Case {
    Case::patched(
        format!(
            "{} node at {}, level {}, its checksum alone wrong",
            name(node),
            node.at,
            node.level
        ),
        vec![(node.at as u64, vec![image[node.at] ^ 1])],
    )
}

/// For each bset of @node, its last key gone and its checksum right: nothing on the disk says it.
/// Not for one that would then take a block less, which moves what follows it.
fn last_key_gone(image: &[u8], node: &Node, block: usize) -> Vec<Case> {
    const WORD: usize = size_of::<u64>();
    let mut cases = Vec::new();
    for &(from, to) in &node.bsets {
        let first = from == node.at;
        let u64s = if first {
            let n = BtreeNodeFirstEntry::<Unvalidated>::from_bytes(&image[from..]);
            n.unwrap().keys.u64s()
        } else {
            let n = BtreeNodeEntry::<Unvalidated>::from_bytes(&image[from..]);
            n.unwrap().keys.u64s()
        };
        // The keys follow the length of them all; each begins with its own length, in a byte.
        let keys = to - u64s * WORD;
        let (mut last, mut next) = (keys, keys);
        while next < to {
            last = next;
            next += usize::from(image[next]) * WORD;
        }
        assert_eq!(next, to, "keys of {} at {from}", name(node));
        let blocks = |end: usize| (end - node.at).div_ceil(block);
        if last == keys || blocks(last) != blocks(to) {
            continue;
        }
        let mut bytes = image[from..to].to_vec();
        let left = ((last - keys) / WORD) as u16;
        let length = keys - from - size_of::<u16>();
        bytes[length..length + size_of::<u16>()].copy_from_slice(&left.to_le_bytes());
        let made = summed(&bytes, first, from - node.at).unwrap();
        assert_eq!(made.len(), last - from);
        cases.push(Case::patched(
            format!(
                "{} node at {}, the last key of the bset at {} gone, checksum right",
                name(node),
                node.at,
                from - node.at
            ),
            vec![(from as u64, made)],
        ));
    }
    cases
}

/// @image's superblocks with the root of @from recorded as that of @to, checksums right.
fn relabelled(image: &[u8], from: Btree, to: Btree) -> Vec<Patch> {
    let relabel = |sb: &mut Vec<u8>| {
        let word = |at: usize| u32::from_le_bytes(sb[at..at + 4].try_into().unwrap());
        let mut at = size_of::<SbHead>();
        while word(at + 4) != SbFieldType::clean.0 {
            at += word(at) as usize * size_of::<u64>();
        }
        let end = at + word(at) as usize * size_of::<u64>();
        // Entries as in the journal: 16 bits the length in u64s, 8 the btree, 8 the level, 8 the type.
        at += size_of::<SbFieldClean>();
        while at < end {
            let len = u16::from_le_bytes(sb[at..at + 2].try_into().unwrap());
            if u32::from(sb[at + 4]) == JsetEntryType::btree_root.0
                && u32::from(sb[at + 2]) == from.0
            {
                sb[at + 2] = to.0 as u8;
                return;
            }
            at += (1 + usize::from(len)) * size_of::<u64>();
        }
        panic!("no root of {:?} in the superblock", from.name());
    };
    superblocks_with(image, relabel, |_| ())
}

fn name(node: &Node) -> &'static str {
    node.btree.name().unwrap_or("?")
}

/// What a case's faults are to its answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Rule {
    /// The disk is damaged: a wrong answer needs that known when it is given.
    Damaged,
    /// The disk is sound and a read fails: a wrong answer needs that known when it is given, and
    /// nothing says damage.
    Sound,
}

impl Rule {
    /// The least a wrong answer must come with.
    fn needs(self) -> State {
        match self {
            Rule::Damaged => State::Damaged,
            Rule::Sound => State::Unread,
        }
    }
}

/// How a case ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum End {
    Right,
    /// The undamaged image's answers, damage or a failed read shown.
    RightKnown,
    /// No wrong answer, but calls that failed.
    Failed,
    /// It did not open.
    Refused,
    /// Wrong answers, each with what the rule needs known.
    WrongKnown,
    /// A wrong answer, and nothing said so when it was given.
    WrongSilent,
    /// A file opened and gave wrong bytes.
    WrongFile,
    /// A sound disk called damaged.
    FalseAlarm,
    /// The time limit, no answer before it wrong without being known.
    Timeout,
    /// The process died, or the engine panicked.
    Crash,
}

fn end_text(end: End) -> &'static str {
    match end {
        End::Right => "right",
        End::RightKnown => "right, but known",
        End::Failed => "a call failed",
        End::Refused => "not opened",
        End::WrongKnown => "wrong, known",
        End::WrongSilent => "WRONG AND SILENT",
        End::WrongFile => "WRONG FILE GIVEN",
        End::FalseAlarm => "SOUND, CALLED DAMAGED",
        End::Timeout => "TIMEOUT",
        End::Crash => "CRASH",
    }
}

/// What a child tells its parent, each with a state and a note: a wrong answer, then one of the
/// others as the case ends.
const WRONG: &str = "wrong";
const WALKED: &str = "walked";
const CALL_FAILED: &str = "call failed";
const REFUSED: &str = "refused";
const CRASHED: &str = "crashed";
/// A file held back, its note the kind and the path; and one given out with wrong bytes.
const HELD_BACK: &str = "held";
const WRONG_FILE: &str = "wrong file";
/// What the child that asks nobody tells of a file of the undamaged image: other bytes or none of
/// that name, or a read that fails. The last line has the case's end.
const RAW_WRONG: &str = "raw wrong";
const RAW_FAILED: &str = "raw failed";
const RAW_DONE: &str = "raw done";

fn tell(what: &str, state: State, note: &str) {
    let note = note.replace(['\n', '\t'], " ");
    println!("\n{TO_PARENT}{what}\t{state:?}\t{note}");
}

/// A line of [`tell`]'s.
fn told(line: &str) -> (&str, State, &str) {
    let mut words = line.splitn(3, '\t');
    let mut word = || words.next().unwrap_or_else(|| panic!("{line}"));
    let (what, state) = (word(), word());
    let state = [State::NothingMet, State::Unread, State::Damaged]
        .into_iter()
        .find(|s| format!("{s:?}") == state)
        .unwrap_or_else(|| panic!("{line}"));
    (what, state, word())
}

/// The child: walks the image undamaged, then a case for each line on stdin, its faults as
/// [`faults_text`] writes them.
fn child(image: &Path) {
    let reads = Arc::default();
    let base = walk(image, Faults::default(), None, &reads, None)
        .unwrap_or_else(|e| panic!("{e}"))
        .tree;
    println!("\n{TO_PARENT}ready");
    for line in std::io::stdin().lines() {
        let faults = parse_faults(&line.unwrap());
        reads.lock().unwrap().clear();
        match walk(image, faults, None, &reads, Some(&base)) {
            // A panic in the open; one in a later call ends the walk's own next call.
            Err(e) if e.contains("poisoned") => {
                tell(CRASHED, State::NothingMet, &e);
                return;
            }
            Err(e) => tell(REFUSED, State::NothingMet, &e),
            Ok(seen) => {
                let what = if seen.errors.is_empty() {
                    WALKED
                } else {
                    CALL_FAILED
                };
                for (path, kind) in &seen.held {
                    tell(HELD_BACK, State::NothingMet, &format!("{kind:?} {path}"));
                }
                if let Some(what) = &seen.wrong_file {
                    tell(WRONG_FILE, seen.damage.state(), what);
                }
                tell(what, seen.damage.state(), &note(&seen));
            }
        }
    }
}

/// The regular files of @vol by path, symlinks left out: their bytes, or none if a read failed.
fn raw_files(
    vol: &mut Volume,
    dir: SubvolInum,
    path: &str,
    above: &mut Vec<SubvolInum>,
    files: &mut BTreeMap<String, Option<Vec<u8>>>,
) {
    if above.contains(&dir) {
        return;
    }
    // A folder that does not list: its files are missing from @files.
    let Ok(entries) = vol.read_dir(dir) else {
        return;
    };
    above.push(dir);
    for entry in entries {
        let below = format!("{path}/{}", entry.name.to_string_lossy());
        match vol.stat(entry.inum).map(|st| (st.kind, st.size)) {
            Ok((Ino::Dir, _)) => raw_files(vol, entry.inum, &below, above, files),
            Ok((Ino::File, size)) => {
                // A damaged size is no reason to ask for that much memory.
                let mut data = vec![0; size.min(RAW_FILE_MAX) as usize];
                let read = vol.read_at(entry.inum, 0, &mut data).ok();
                files.insert(below, read.map(|_| data));
            }
            Ok(_) => {}
            Err(_) => {
                files.insert(below, None);
            }
        }
    }
    above.pop();
}

/// The files of @image with @faults, read below the app, which nobody asks whether they can be
/// trusted.
fn raw_walk(image: &Path, faults: Faults) -> Result<BTreeMap<String, Option<Vec<u8>>>, String> {
    let dev = overlay(image, faults, None, &Arc::default());
    let engine = abfs_fs_read::open_engine(&[dev], None).map_err(|e| e.to_string())?;
    let mut vol = Volume::new(engine).map_err(|e| e.to_string())?;
    let mut files = BTreeMap::new();
    let root = vol.root();
    raw_files(&mut vol, root, "", &mut Vec::new(), &mut files);
    if let Err(e) = vol.close() {
        println!("damage: {e}");
    }
    Ok(files)
}

/// The other child: for each case, what each file would have given had it been opened.
fn raw_child(image: &Path) {
    abfs_fs_read::init();
    let base = raw_walk(image, Faults::default()).unwrap_or_else(|e| panic!("{e}"));
    println!("\n{TO_PARENT}ready");
    for line in std::io::stdin().lines() {
        if let Ok(files) = raw_walk(image, parse_faults(&line.unwrap())) {
            for (path, want) in &base {
                match files.get(path) {
                    Some(got) if got == want => {}
                    Some(None) => tell(RAW_FAILED, State::NothingMet, path),
                    _ => tell(RAW_WRONG, State::NothingMet, path),
                }
            }
        }
        tell(RAW_DONE, State::NothingMet, "");
    }
}

/// What failed and what was known at the end of a walk, on one line.
fn note(seen: &Seen) -> String {
    let mut note = String::new();
    if let Some(e) = seen.errors.first() {
        write!(note, "{} failed: {e}; ", seen.errors.len()).unwrap();
    }
    for origin in [Origin::Recorded, Origin::Found, Origin::Unread] {
        if seen.damage.has(origin) {
            write!(note, "{}; ", seen.damage.line(origin)).unwrap();
        }
    }
    note
}

/// @faults as words: `offset=hex` a patch, `!offset` a place never read, `?offset` one that fails
/// once.
fn faults_text(faults: &Faults) -> String {
    let patches = faults.patches.iter().map(|(at, bytes)| {
        let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
        format!("{at}={hex}")
    });
    let bad = faults.bad.iter().map(|at| format!("!{at}"));
    let once = faults.bad_once.iter().map(|at| format!("?{at}"));
    patches.chain(bad).chain(once).collect::<Vec<_>>().join(" ")
}

fn parse_faults(line: &str) -> Faults {
    let mut faults = Faults::default();
    for word in line.split(' ') {
        if let Some(at) = word.strip_prefix('!') {
            faults.bad.push(at.parse().unwrap());
        } else if let Some(at) = word.strip_prefix('?') {
            faults.bad_once.push(at.parse().unwrap());
        } else {
            let (at, hex) = word.split_once('=').unwrap();
            let bytes = (0..hex.len())
                .step_by(2)
                .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
                .collect();
            faults.patches.push((at.parse().unwrap(), bytes));
        }
    }
    faults
}

/// A child process for cases on an image, and its answers.
struct Runner {
    child: Child,
    stdin: ChildStdin,
    lines: Receiver<String>,
    /// After a timeout or a crash: of no more use.
    spent: bool,
}

impl Runner {
    /// The child @kind, [`CHILD_ENV`] or [`RAW_ENV`], on @image.
    fn start(image: &Path, kind: &str) -> Runner {
        let mut child = Command::new(std::env::current_exe().unwrap())
            .env(kind, image)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let (stdin, stdout) = (child.stdin.take().unwrap(), child.stdout.take().unwrap());
        let (send, lines) = channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).split(b'\n') {
                let line = String::from_utf8_lossy(&line.unwrap()).into_owned();
                if let Some(text) = line.strip_prefix(TO_PARENT)
                    && send.send(text.to_string()).is_err()
                {
                    return;
                }
            }
        });
        let runner = Runner {
            child,
            stdin,
            lines,
            spent: false,
        };
        let ready = runner.lines.recv_timeout(START_LIMIT);
        assert_eq!(
            ready.as_deref(),
            Ok("ready"),
            "{}: the child",
            image.display()
        );
        runner
    }

    /// What each file would have given in @case: the paths of those with other bytes or none, and of
    /// those whose reads fail. None if that is not known: a timeout or a crash.
    fn raw(&mut self, case: &Case) -> Option<Raw> {
        writeln!(self.stdin, "{}", faults_text(&case.faults)).unwrap();
        let limit = Instant::now() + CASE_LIMIT;
        let mut raw = Raw::default();
        loop {
            let left = limit.saturating_duration_since(Instant::now());
            let Ok(line) = self.lines.recv_timeout(left) else {
                self.spent = true;
                return None;
            };
            let (what, _, path) = told(&line);
            match what {
                RAW_WRONG => raw.wrong.insert(path.to_string()),
                RAW_FAILED => raw.failed.insert(path.to_string()),
                RAW_DONE => return Some(raw),
                _ => panic!("{line}"),
            };
        }
    }

    /// @case's end by @rule, and the files held back in it.
    fn run(&mut self, case: &Case, rule: Rule) -> (End, String, Held) {
        writeln!(self.stdin, "{}", faults_text(&case.faults)).unwrap();
        let limit = Instant::now() + CASE_LIMIT;
        let mut lowest = State::Damaged;
        let mut wrong = None;
        let mut wrong_file = None;
        let mut held = Held::new();
        let (end, state, note) = loop {
            let left = limit.saturating_duration_since(Instant::now());
            let line = match self.lines.recv_timeout(left) {
                Ok(line) => line,
                Err(RecvTimeoutError::Timeout) => {
                    break (
                        End::Timeout,
                        State::NothingMet,
                        format!("over {CASE_LIMIT:?}"),
                    );
                }
                Err(RecvTimeoutError::Disconnected) => {
                    break (End::Crash, State::NothingMet, "the process died".into());
                }
            };
            let (what, state, note) = told(&line);
            let end = match what {
                WRONG => {
                    lowest = state;
                    wrong = Some(format!("wrong when {state:?}: {note}; "));
                    continue;
                }
                HELD_BACK => {
                    let (kind, path) = note.split_once(' ').unwrap();
                    let kind = HELD.iter().position(|k| format!("{k:?}") == kind);
                    held.push((kind.unwrap(), path.to_string()));
                    continue;
                }
                WRONG_FILE => {
                    wrong_file = Some(format!("given: {note}; "));
                    continue;
                }
                WALKED if state == State::NothingMet && held.is_empty() => End::Right,
                WALKED => End::RightKnown,
                CALL_FAILED => End::Failed,
                REFUSED => End::Refused,
                CRASHED => End::Crash,
                _ => panic!("{line}"),
            };
            break (end, state, note.to_string());
        };
        self.spent = matches!(end, End::Timeout | End::Crash);
        let not_unread = |(kind, _): &(usize, String)| HELD[*kind] != Kind::Unread;
        let damaged = state == State::Damaged
            || (wrong.is_some() && lowest == State::Damaged)
            || held.iter().any(not_unread);
        let end = match end {
            End::Crash => End::Crash,
            _ if wrong_file.is_some() => End::WrongFile,
            _ if wrong.is_some() && lowest < rule.needs() => End::WrongSilent,
            _ if rule == Rule::Sound && damaged => End::FalseAlarm,
            End::Timeout => End::Timeout,
            _ if wrong.is_some() => End::WrongKnown,
            end => end,
        };
        let given = wrong_file.unwrap_or_default();
        (end, given + &wrong.unwrap_or_default() + &note, held)
    }
}

impl Drop for Runner {
    fn drop(&mut self) {
        // It may have ended by itself; waiting for it says so either way.
        if let Err(e) = self.child.kill() {
            eprintln!("damage: ending a child: {e}");
        }
        self.child.wait().unwrap();
    }
}

type Counts = BTreeMap<End, usize>;

/// The files held back in a case: the place of the kind in [`HELD`], and the path.
type Held = Vec<(usize, String)>;

/// See [`Runner::raw`].
#[derive(Default)]
struct Raw {
    wrong: BTreeSet<String>,
    failed: BTreeSet<String>,
}

/// Of the files held back with one kind, how many would have been wrong, would have failed, or
/// were right; symlinks and the files of cases with nothing to compare apart.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Tally {
    wrong: usize,
    failed: usize,
    right: usize,
    unknown: usize,
}

/// For each kind of [`HELD`].
type Tallies = [Tally; HELD.len()];

fn tally(held: &Held, raw: Option<&Raw>, links: &BTreeSet<String>, into: &mut Tallies) {
    for (kind, path) in held {
        let into = &mut into[*kind];
        *match raw {
            _ if links.contains(path) => &mut into.unknown,
            None => &mut into.unknown,
            Some(raw) if raw.wrong.contains(path) => &mut into.wrong,
            Some(raw) if raw.failed.contains(path) => &mut into.failed,
            Some(_) => &mut into.right,
        } += 1;
    }
}

fn tallies_text(tallies: &Tallies) -> String {
    let texts = HELD.iter().zip(tallies).map(|(kind, t)| {
        format!(
            "{kind:?}: {} wrong, {} failing, {} right, {} not compared",
            t.wrong, t.failed, t.right, t.unknown
        )
    });
    texts.collect::<Vec<_>>().join("; ")
}

/// What the cases of a kind came to.
#[derive(Default)]
struct Total {
    ends: Counts,
    held: Tallies,
}

/// The symlinks below @dir, by path as a walk has them: no undamaged bytes to compare with.
fn symlinks(dir: &Path, path: &str, into: &mut BTreeSet<String>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let entry = entry.unwrap();
        let below = format!("{path}/{}", entry.file_name().to_str().unwrap());
        let kind = entry.file_type().unwrap();
        if kind.is_dir() {
            symlinks(&entry.path(), &below, into);
        } else if kind.is_symlink() {
            into.insert(below);
        }
    }
}

/// @cases run on @image, judged by @rule, printed and counted in @total too. The files held back in
/// them, by kind.
fn run(name: &str, image: &Path, rule: Rule, cases: &[Case], total: &mut Total) -> Tallies {
    let start = Instant::now();
    let mut counts = Counts::new();
    let mut tallies = Tallies::default();
    let mut links = BTreeSet::new();
    symlinks(&image.with_file_name("tree"), "", &mut links);
    let mut runner: Option<Runner> = None;
    let mut below: Option<Runner> = None;
    for case in cases {
        let (end, note, held) = runner
            .get_or_insert_with(|| Runner::start(image, CHILD_ENV))
            .run(case, rule);
        let raw = below
            .get_or_insert_with(|| Runner::start(image, RAW_ENV))
            .raw(case);
        runner = runner.filter(|r| !r.spent);
        below = below.filter(|r| !r.spent);
        let mut of_case = Tallies::default();
        tally(&held, raw.as_ref(), &links, &mut of_case);
        tally(&held, raw.as_ref(), &links, &mut tallies);
        tally(&held, raw.as_ref(), &links, &mut total.held);
        *counts.entry(end).or_default() += 1;
        *total.ends.entry(end).or_default() += 1;
        let of_case = if held.is_empty() {
            String::new()
        } else {
            format!("held back: {}; ", tallies_text(&of_case))
        };
        println!(
            "damage: case: {name}: {}: {}: {of_case}{note}",
            case.what,
            end_text(end)
        );
    }
    let ends: Vec<String> = counts
        .iter()
        .map(|(end, n)| format!("{n} {}", end_text(*end)))
        .collect();
    println!(
        "damage: {name}: counted: {} cases: {}; files held back: {} ({:.1} s)",
        cases.len(),
        ends.join("; "),
        tallies_text(&tallies),
        start.elapsed().as_secs_f32()
    );
    tallies
}

/// Files held back for a reason that is made, each kind by itself:
/// - cannot be verified: the checksum alone of a node is wrong, in each btree on the way to a file
///   and at every level. Every file held back is right, and that is all that is known;
/// - damaged: an extent is gone and no checksum says it. The file's inode does.
fn check_kinds(
    smoke: &Path,
    smoke_bytes: &[u8],
    smoke_nodes: &[Node],
    many: &Path,
    many_bytes: &[u8],
    many_nodes: &[Node],
) {
    const ON_THE_WAY: [Btree; 5] = [
        Btree::dirents,
        Btree::inodes,
        Btree::extents,
        Btree::subvolumes,
        Btree::snapshots,
    ];
    let [damaged, unverified, unread] = [0, 1, 2];
    let mut total = Total::default();
    let mut inner = 0;
    for btree in ON_THE_WAY {
        let of = |nodes: &[Node], bytes: &[u8], inner: bool| -> Vec<Case> {
            nodes
                .iter()
                .filter(|n| n.btree == btree && (n.level > 0 || !inner))
                .map(|n| csum_only(bytes, n))
                .collect()
        };
        let of_smoke = of(smoke_nodes, smoke_bytes, false);
        assert!(!of_smoke.is_empty(), "no node of {:?} read", btree.name());
        let of_many = of(many_nodes, many_bytes, true);
        inner += of_many.len();
        for (image, name, cases) in [(smoke, "smoke", of_smoke), (many, "many", of_many)] {
            let name = format!("{name} {}, a checksum alone wrong", btree.name().unwrap());
            for case in cases {
                let what = case.what.clone();
                let held = run(&name, image, Rule::Damaged, &[case], &mut total);
                let Tally {
                    wrong,
                    failed,
                    right,
                    ..
                } = held[unverified];
                assert!(
                    wrong == 0 && failed == 0 && right > 0,
                    "{name}: {what}: {held:?}"
                );
                assert_eq!(held[damaged], Tally::default(), "{name}: {what}");
                assert_eq!(held[unread], Tally::default(), "{name}: {what}");
            }
        }
    }
    assert!(inner > 0, "many: no node above the leaves");
    let block = cast_plain::<SbHead>(&smoke_bytes[SB_AT..])
        .unwrap()
        .block_size
        .get();
    let gone: Vec<Case> = smoke_nodes
        .iter()
        .filter(|n| n.btree == Btree::extents && n.level == 0)
        .flat_map(|n| last_key_gone(smoke_bytes, n, usize::from(block) * SECTOR))
        .collect();
    let name = "smoke extents, a key gone and the checksum right";
    let held = run(name, smoke, Rule::Damaged, &gone, &mut total);
    assert!(held[damaged].wrong > 0, "{name}: {held:?}");
    assert_eq!(held[unverified], Tally::default(), "{name}");
    let given = total.ends.get(&End::WrongFile).copied().unwrap_or(0);
    assert_eq!(given, 0, "a wrong file was given out");
    println!(
        "damage: kinds: ok: files held back: {}",
        tallies_text(&total.held)
    );
}

/// The root of a btree that is never empty, recorded as another's (docs/gaps.md G37, E11): the disk
/// does not open, or says which btree lost data, and the root folder is damaged.
fn check_relabelled(image: &Path, bytes: &[u8]) {
    let mut said = Vec::new();
    for btree in [
        Btree::dirents,
        Btree::inodes,
        Btree::subvolumes,
        Btree::snapshots,
    ] {
        let name = btree.name().unwrap();
        let faults = Faults {
            patches: relabelled(bytes, btree, Btree::quotas),
            ..Faults::default()
        };
        let root =
            match api::open_source(overlay(image, faults, None, &Arc::default()), name.into()) {
                Ok(root) => root,
                Err(e) => {
                    said.push(format!("{name}: not opened: {e}"));
                    continue;
                }
            };
        let lost = Sign::LostBtree(name);
        let known = damage(&root);
        assert!(
            known.signs(Origin::Found).any(|s| *s == lost),
            "{name}: {known:?}"
        );
        let doubt = api::doubt(format!("{root}:1:4096")).unwrap();
        let kind = doubt.as_ref().map(|d| d.kind);
        assert_eq!(kind, Some(DoubtKind::Damaged), "{name}: {doubt:?}");
        said.push(format!("{name}: damaged"));
        api::close(root).unwrap();
    }
    assert!(said.iter().any(|s| s == "dirents: damaged"), "{said:?}");
    println!("damage: a root relabelled: ok: {}", said.join("; "));
}

fn images() -> PathBuf {
    if let Some(dir) = std::env::var_os("ABFS_APP_IMAGES") {
        return dir.into();
    }
    let abfs = std::env::var_os("ABFS").unwrap_or_else(|| "/var/tmp/abfs".into());
    Path::new(&abfs).join("images")
}

fn main() -> ExitCode {
    if let Some(image) = std::env::var_os(RAW_ENV) {
        raw_child(Path::new(&image));
        return ExitCode::SUCCESS;
    }
    if let Some(image) = std::env::var_os(CHILD_ENV) {
        child(Path::new(&image));
        return ExitCode::SUCCESS;
    }
    if !std::env::args().any(|a| a == "--ignored" || a == "--include-ignored") {
        println!(
            "damage: ignored: needs the images of scripts/make-test-image.sh \
             (scripts/host-smoke.sh runs it with --ignored)"
        );
        return ExitCode::SUCCESS;
    }
    let dir = images();
    let at = |kind: &str, file: &str| (dir.join(kind).join(file), dir.join(kind).join("tree"));
    let (smoke, smoke_tree) = at("smoke", "smoke.img");
    let (many, many_tree) = at("many", "many.img");

    let (_, smoke_reads) = undamaged("smoke", &smoke, Vec::new(), &smoke_tree);
    let (_, many_reads) = undamaged("many", &many, Vec::new(), &many_tree);
    for (kind, file) in [
        ("compressed", "compressed.img"),
        ("links", "links.img"),
        ("encrypted", "clear-key.img"),
    ] {
        let (image, tree) = at(kind, file);
        undamaged(file, &image, Vec::new(), &tree);
    }
    // Compressed extents of a type the superblock does not name: the engine counts an error and
    // closes with `shutdown_with_errors_fixed`, and nothing is damaged.
    let (compressed, tree) = at("compressed", "compressed.img");
    let unnamed = superblocks(&std::fs::read(&compressed).unwrap(), |sb| {
        sb.features -= SbFeatures::zstd;
        sb.set_compression_type_lo(0);
        sb.set_compression_type_hi(0);
    });
    undamaged(
        "compressed.img, zstd not named in the superblock",
        &compressed,
        unnamed,
        &tree,
    );
    let sound = std::env::var_os(SOUND_ENV).unwrap_or_default();
    for dir in std::env::split_paths(&sound).filter(|d| !d.as_os_str().is_empty()) {
        let name = dir.file_name().unwrap().to_str().unwrap();
        let image = dir.join(format!("{name}.img"));
        undamaged(name, &image, Vec::new(), &dir.join("tree"));
    }
    let smoke_bytes = std::fs::read(&smoke).unwrap();
    let (unclean, unclean_tree) = at("unclean", "unclean.img");
    let unclean_reads = check_unclean(&unclean, &unclean_tree);

    // Errors of long ago are no damage, and do not hide a new one of the same kind: the flips in the
    // smoke image are made on this too.
    let history = superblocks_with(&smoke_bytes, with_history, |_| ());
    let with = "smoke, with a history of every kind of error";
    undamaged(with, &smoke, history.clone(), &smoke_tree);

    let recorded = superblocks(&smoke_bytes, |sb| sb.set_has_errors(true));
    let recorded = Faults {
        patches: recorded,
        ..Faults::default()
    };
    let seen = walk(&smoke, recorded, None, &Arc::default(), None).unwrap();
    assert!(seen.errors.is_empty(), "{:?}", seen.errors);
    assert!(
        seen.damage.has(Origin::Recorded) && !seen.damage.has(Origin::Found),
        "{:?}",
        seen.damage
    );
    println!(
        "damage: recorded: ok: {}",
        seen.damage.line(Origin::Recorded)
    );

    let half = smoke_reads.len() / 2;
    let seen = walk(&smoke, Faults::default(), Some(half), &Arc::default(), None).unwrap();
    assert!(!seen.errors.is_empty(), "unplugged and nothing failed");
    assert_eq!(seen.damage.state(), State::Unread, "{:?}", seen.damage);
    println!("damage: unplugged at read {half}: ok: reads failed, no damage shown");

    let mut rng = Rng(0);
    let (mut flips, mut sums) = (Total::default(), Total::default());
    let smoke_nodes = nodes(&smoke_bytes, &smoke_reads);
    for btree in BTREES {
        let of: Vec<&Node> = smoke_nodes.iter().filter(|n| n.btree == btree).collect();
        assert!(!of.is_empty(), "no node of {:?} read", btree.name());
        let mut pick = |n: usize, make: fn(&mut Rng, &[u8], &Node) -> Case| -> Vec<Case> {
            (0..n)
                .map(|i| make(&mut rng, &smoke_bytes, of[i % of.len()]))
                .collect()
        };
        let name = format!("smoke {}", name(of[0]));
        let mut cases = pick(SMOKE_FLIPS, flip);
        for case in &mut cases {
            case.faults.patches.extend(history.iter().cloned());
        }
        run(&name, &smoke, Rule::Damaged, &cases, &mut flips);
        let name = format!("{name}, checksum made again");
        let cases = pick(SMOKE_REMADE, remade);
        run(&name, &smoke, Rule::Damaged, &cases, &mut sums);
    }
    let many_bytes = std::fs::read(&many).unwrap();
    let many_nodes = nodes(&many_bytes, &many_reads);
    check_kinds(
        &smoke,
        &smoke_bytes,
        &smoke_nodes,
        &many,
        &many_bytes,
        &many_nodes,
    );
    check_relabelled(&smoke, &smoke_bytes);
    drop(smoke_bytes);
    for btree in BTREES {
        let mut of: Vec<&Node> = many_nodes
            .iter()
            .filter(|n| n.btree == btree && n.level == 0)
            .collect();
        of.sort_by_key(|n| std::cmp::Reverse(n.read));
        of.truncate(LATE_NODES);
        let at: Vec<String> = of.iter().map(|n| n.read.to_string()).collect();
        let name = format!(
            "many {}, nodes met at read {} of {}",
            name(of[0]),
            at.join(", "),
            many_reads.len()
        );
        let cases: Vec<Case> = (0..of.len() * LATE_FLIPS)
            .map(|i| flip(&mut rng, &many_bytes, of[i % of.len()]))
            .collect();
        run(&name, &many, Rule::Damaged, &cases, &mut flips);
    }
    let cases: Vec<Case> = many_nodes
        .iter()
        .filter(|n| n.btree == Btree::dirents && n.level == 0)
        .filter_map(|n| bset_lost(&many_bytes, &many_reads, &many_nodes, n))
        .take(LOST_BSETS)
        .collect();
    let name = "many dirents, a read of data failed before";
    run(name, &many, Rule::Damaged, &cases, &mut flips);
    drop(many_bytes);

    let unclean_bytes = std::fs::read(&unclean).unwrap();
    let entries = journal(&unclean_bytes);
    check_torn(&unclean, &entries);
    let newest = entries.iter().rfind(|e| e.flush).unwrap();
    let flush = format!("newest flush of the journal at {}", newest.at);
    let cases: Vec<Case> = nodes(&unclean_bytes, &unclean_reads)
        .iter()
        .filter(|n| BTREES.contains(&n.btree))
        .flat_map(unreadable_node)
        .chain(unreadable(&flush, newest.at))
        .collect();
    drop(unclean_bytes);
    let mut unread = Total::default();
    let name = "unclean, nodes or the newest flush unreadable";
    run(name, &unclean, Rule::Sound, &cases, &mut unread);
    let held = unread.held[HELD.iter().position(|k| *k == Kind::Unread).unwrap()];
    assert_ne!(held, Tally::default(), "no file held back as unread");

    let n = |total: &Total, end| total.ends.get(&end).copied().unwrap_or(0);
    let mut fail = false;
    for (what, counts, bad) in [
        (
            "damaged",
            &flips,
            &[
                End::WrongFile,
                End::WrongSilent,
                End::FalseAlarm,
                End::Crash,
            ][..],
        ),
        (
            "sound, a read failed",
            &unread,
            &[
                End::WrongFile,
                End::WrongSilent,
                End::FalseAlarm,
                End::Crash,
            ],
        ),
        ("checksum made again", &sums, &[End::Crash]),
    ] {
        for &end in bad.iter().filter(|end| n(counts, **end) > 0) {
            println!(
                "damage: FAIL: {what}: {} times {}",
                n(counts, end),
                end_text(end)
            );
            fail = true;
        }
    }
    for (what, counts) in [("damaged", &flips), ("sound, a read failed", &unread)] {
        if n(counts, End::WrongKnown) == 0 {
            println!("damage: FAIL: {what}: no answer was wrong: nothing tested");
            fail = true;
        }
    }
    if [&flips, &unread]
        .iter()
        .all(|t| t.held.iter().all(|t| t.wrong == 0))
    {
        println!("damage: FAIL: no file held back was wrong: nothing tested");
        fail = true;
    }
    for (what, total) in [
        ("damaged", &flips),
        ("sound, a read failed", &unread),
        ("checksum made again, not judged", &sums),
    ] {
        println!(
            "damage: files held back, {what}: ok: {}; wrong ones given out in {} cases",
            tallies_text(&total.held),
            n(total, End::WrongFile)
        );
    }
    if fail {
        return ExitCode::FAILURE;
    }
    println!(
        "damage: rule: ok: {} cases of damage, {} with wrong answers, the damage known at each; \
         {} of a sound disk with failed reads, {} with wrong answers, the failure known at each, \
         none called damaged; {} timeouts; checksum made again (not judged): {} cases, {} wrong \
         and silent, {} with a wrong file, {} timeouts",
        flips.ends.values().sum::<usize>(),
        n(&flips, End::WrongKnown),
        unread.ends.values().sum::<usize>(),
        n(&unread, End::WrongKnown),
        n(&flips, End::Timeout) + n(&unread, End::Timeout),
        sums.ends.values().sum::<usize>(),
        n(&sums, End::WrongSilent),
        n(&sums, End::WrongFile),
        n(&sums, End::Timeout)
    );
    println!("damage: passed");
    ExitCode::SUCCESS
}
