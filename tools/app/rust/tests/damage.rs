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
use abfs_app::mime;
use abfs_app::rows::Value;
use abfs_block_source::FileSource;
use abfs_fs_read::{Damage, NamedSource, Origin, State};
use bcachefs_kernel::data::checksum::csum_vstruct;
use bcachefs_kernel::data_structures::enum_array::ArrayEnum;
use bcachefs_kernel::format::{
    Btree, BtreeNodeEntry, BtreeNodeFirstEntry, Csum, Jset, Sb, SbFeatures, SbFieldType, SbHead,
};
use bcachefs_kernel::os::block_source::{BlockSource, IoCause, SourceError};
use bcachefs_kernel::sb::errors_format::SbErrorId;
use bcachefs_kernel::util::vstructs::{Unvalidated, cast_plain};

/// Set for a child process: the image it runs cases on.
const CHILD_ENV: &str = "ABFS_DAMAGE_CHILD";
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
}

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

    /// The file read to its end, or to the first piece that is wrong.
    fn file(&mut self, id: String, path: &str) {
        let base = self.base.and_then(|b| b.files.get(path));
        let mut data = Vec::new();
        let opened = match api::open(id, "r") {
            Ok(opened) => opened,
            Err(e) => return self.errors.push(format!("{path}: {e}")),
        };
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
                    self.wrong(&format!(
                        "{path}: {} bytes at {at}, {zeroes} of them zero, not the {} there",
                        piece.len(),
                        want.len()
                    ));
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
    damage: Damage,
}

/// The image opened with @faults and walked, compared with @base. Err: it does not open.
fn walk(
    image: &Path,
    faults: Faults,
    gone_after: Option<usize>,
    reads: &Arc<Mutex<Vec<u64>>>,
    base: Option<&Tree>,
) -> Result<Seen, String> {
    let source = Overlay {
        image: FileSource::open(image).unwrap(),
        faults,
        failed: Mutex::default(),
        reads: Arc::clone(reads),
        gone_after,
        gone: AtomicBool::new(false),
    };
    let dev = NamedSource {
        name: CString::new("damage.img").unwrap(),
        source: Arc::new(source),
    };
    let root = api::open_source(dev, "damage".into()).map_err(|e| e.to_string())?;
    let mut walk = Walk {
        root: root.clone(),
        base,
        tree: Tree::default(),
        above: Vec::new(),
        lowest: None,
        errors: Vec::new(),
    };
    walk.dir(format!("{root}:1:4096"), "");
    let damage = damage(&root);
    api::close(root).unwrap_or_else(|e| panic!("{e}"));
    Ok(Seen {
        tree: walk.tree,
        errors: walk.errors,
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

/// [`flip`] past the checksum, and the checksum of its bset made again.
fn remade(rng: &mut Rng, image: &[u8], node: &Node) -> Case {
    loop {
        let (from, to) = node.bsets[rng.below(node.bsets.len())];
        let at = from + size_of::<Csum>() + rng.below(to - from - size_of::<Csum>());
        let bit = rng.below(8);
        let mut room = vec![0u64; (to - from).div_ceil(size_of::<u64>())];
        let bytes = bcachefs_kernel::util::vstructs::plain_bytes_mut(&mut room[..]);
        bytes[..to - from].copy_from_slice(&image[from..to]);
        bytes[at - from] ^= 1 << bit;
        let offset = (from - node.at) as u32;
        // A flip in the bset's length leaves nothing to sum, one to an encryption type no key:
        // another is drawn.
        let csum = if offset == 0 {
            BtreeNodeFirstEntry::<Unvalidated>::from_bytes(bytes)
                .ok()
                .filter(|n| size_of_val(*n) == to - from && !n.keys.csum_type().is_encryption())
                .map(|n| csum_vstruct(None, n.keys.csum_type(), n.keys.nonce(offset), n))
        } else {
            BtreeNodeEntry::<Unvalidated>::from_bytes(bytes)
                .ok()
                .filter(|n| size_of_val(*n) == to - from && !n.keys.csum_type().is_encryption())
                .map(|n| csum_vstruct(None, n.keys.csum_type(), n.keys.nonce(offset), n))
        };
        let Some(csum) = csum else { continue };
        let sum = [csum.lo.get().to_le_bytes(), csum.hi.get().to_le_bytes()].concat();
        return Case::patched(
            format!(
                "{} node at {}, byte {}, bit {bit}, checksum made again",
                name(node),
                node.at,
                at - node.at
            ),
            vec![(at as u64, vec![image[at] ^ 1 << bit]), (from as u64, sum)],
        );
    }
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
                tell(what, seen.damage.state(), &note(&seen));
            }
        }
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
    fn start(image: &Path) -> Runner {
        let mut child = Command::new(std::env::current_exe().unwrap())
            .env(CHILD_ENV, image)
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

    /// @case's end by @rule.
    fn run(&mut self, case: &Case, rule: Rule) -> (End, String) {
        writeln!(self.stdin, "{}", faults_text(&case.faults)).unwrap();
        let limit = Instant::now() + CASE_LIMIT;
        let mut lowest = State::Damaged;
        let mut wrong = None;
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
                WALKED if state == State::NothingMet => End::Right,
                WALKED => End::RightKnown,
                CALL_FAILED => End::Failed,
                REFUSED => End::Refused,
                CRASHED => End::Crash,
                _ => panic!("{line}"),
            };
            break (end, state, note.to_string());
        };
        self.spent = matches!(end, End::Timeout | End::Crash);
        let damaged = state == State::Damaged || (wrong.is_some() && lowest == State::Damaged);
        let end = match end {
            End::Crash => End::Crash,
            _ if wrong.is_some() && lowest < rule.needs() => End::WrongSilent,
            _ if rule == Rule::Sound && damaged => End::FalseAlarm,
            End::Timeout => End::Timeout,
            _ if wrong.is_some() => End::WrongKnown,
            end => end,
        };
        (end, wrong.unwrap_or_default() + &note)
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

/// @cases run on @image, judged by @rule, printed and counted.
fn run(name: &str, image: &Path, rule: Rule, cases: &[Case], total: &mut Counts) {
    let start = Instant::now();
    let mut counts = Counts::new();
    let mut runner: Option<Runner> = None;
    for case in cases {
        let (end, note) = runner
            .get_or_insert_with(|| Runner::start(image))
            .run(case, rule);
        runner = runner.filter(|r| !r.spent);
        *counts.entry(end).or_default() += 1;
        *total.entry(end).or_default() += 1;
        println!(
            "damage: case: {name}: {}: {}: {note}",
            case.what,
            end_text(end)
        );
    }
    let ends: Vec<String> = counts
        .iter()
        .map(|(end, n)| format!("{n} {}", end_text(*end)))
        .collect();
    println!(
        "damage: {name}: counted: {} cases: {} ({:.1} s)",
        cases.len(),
        ends.join("; "),
        start.elapsed().as_secs_f32()
    );
}

fn images() -> PathBuf {
    if let Some(dir) = std::env::var_os("ABFS_APP_IMAGES") {
        return dir.into();
    }
    let abfs = std::env::var_os("ABFS").unwrap_or_else(|| "/var/tmp/abfs".into());
    Path::new(&abfs).join("images")
}

fn main() -> ExitCode {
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
    let (mut flips, mut sums) = (Counts::new(), Counts::new());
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
    drop(smoke_bytes);

    let many_bytes = std::fs::read(&many).unwrap();
    let many_nodes = nodes(&many_bytes, &many_reads);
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
    let mut unread = Counts::new();
    let name = "unclean, nodes or the newest flush unreadable";
    run(name, &unclean, Rule::Sound, &cases, &mut unread);

    let n = |counts: &Counts, end| counts.get(&end).copied().unwrap_or(0);
    let mut fail = false;
    for (what, counts, bad) in [
        (
            "damaged",
            &flips,
            &[End::WrongSilent, End::FalseAlarm, End::Crash][..],
        ),
        (
            "sound, a read failed",
            &unread,
            &[End::WrongSilent, End::FalseAlarm, End::Crash],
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
    if fail {
        return ExitCode::FAILURE;
    }
    println!(
        "damage: rule: ok: {} cases of damage, {} with wrong answers, the damage known at each; \
         {} of a sound disk with failed reads, {} with wrong answers, the failure known at each, \
         none called damaged; {} timeouts; checksum made again (not judged): {} cases, {} wrong \
         and silent, {} timeouts",
        flips.values().sum::<usize>(),
        n(&flips, End::WrongKnown),
        unread.values().sum::<usize>(),
        n(&unread, End::WrongKnown),
        n(&flips, End::Timeout) + n(&unread, End::Timeout),
        sums.values().sum::<usize>(),
        n(&sums, End::WrongSilent),
        n(&sums, End::Timeout)
    );
    println!("damage: passed");
    ExitCode::SUCCESS
}
