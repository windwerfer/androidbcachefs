// SPDX-License-Identifier: GPL-2.0-only
//! Damaged btree nodes, and whether the app's calls say so (`api::damage`, docs/gaps.md G38). The
//! undamaged images of scripts/make-test-image.sh, one that was never shut down among them, show
//! no damage; one that says it has errors shows damage recorded; one unplugged mid-walk shows
//! none. Then one bit is flipped in a node of the dirents, inodes and extents btrees, the nodes
//! found by their magic among the reads of an undamaged walk: in the smoke image, and in the nodes
//! the walk of the many image reads last. Every listing and every file is compared with the
//! undamaged image's. The rule: when an answer is wrong, the damage is known or a call failed.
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

use std::collections::BTreeMap;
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
use abfs_fs_read::{Damage, NamedSource, Origin};
use bcachefs_kernel::data::checksum::csum_vstruct;
use bcachefs_kernel::format::{
    Btree, BtreeNodeEntry, BtreeNodeFirstEntry, Csum, Sb, SbFeatures, SbHead,
};
use bcachefs_kernel::os::block_source::{BlockSource, SourceError};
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

const SB_AT: usize = 4096;
const SECTOR: usize = 512;
const READ_SIZE: usize = 128 * 1024;
/// How far past the undamaged file's end a file is read whose size is wrong: it may say anything.
const READ_PAST: u64 = 1 << 20;

/// Bytes put over an image's at an offset.
type Patch = (u64, Vec<u8>);

/// An image file with @patches over it, its reads kept, gone from read @gone_after on. The file is
/// never changed.
struct Overlay {
    image: FileSource,
    patches: Vec<Patch>,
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
        self.image.read_at(offset, buf)?;
        for (at, bytes) in &self.patches {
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
#[derive(Default)]
struct Tree {
    dirs: BTreeMap<String, Vec<String>>,
    files: BTreeMap<String, Vec<u8>>,
}

/// A walk's answers that differ from the undamaged image's.
#[derive(Default)]
struct Wrong {
    count: usize,
    /// The first one, and the first the damage was not known at when it was given.
    first: Option<String>,
    unknown_then: Option<String>,
}

struct Walk<'a> {
    root: String,
    base: Option<&'a Tree>,
    tree: Tree,
    /// The directories above, by id: a symlink, or damage, may lead back into one.
    above: Vec<String>,
    wrong: Wrong,
    errors: Vec<String>,
}

impl Walk<'_> {
    fn wrong(&mut self, what: String) {
        self.wrong.count += 1;
        let known = damage(&self.root).is_damaged();
        if !known && self.wrong.unknown_then.is_none() {
            self.wrong.unknown_then = Some(what.clone());
        }
        self.wrong.first.get_or_insert(what);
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
            self.wrong(format!(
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

    fn file(&mut self, id: String, path: &str) {
        let base = self.base.and_then(|b| b.files.get(path));
        let limit = base.map_or(u64::MAX, |b| b.len() as u64 + READ_PAST);
        let mut data = Vec::new();
        let opened = match api::open(id, "r") {
            Ok(opened) => opened,
            Err(e) => return self.errors.push(format!("{path}: {e}")),
        };
        let read = loop {
            if data.len() as u64 >= limit {
                break Ok(());
            }
            match api::read(opened.handle, data.len() as u64, READ_SIZE) {
                Ok(piece) if piece.is_empty() => break Ok(()),
                Ok(piece) => data.extend_from_slice(&piece),
                Err(e) => break Err(e),
            }
        };
        // A closed handle is the registry's own affair; its failure is a bug here.
        api::release(opened.handle).unwrap();
        let sound = base.is_none_or(|b| match read {
            Ok(()) => *b == data,
            Err(_) => b.starts_with(&data),
        });
        if !sound {
            let zeroes = data.iter().filter(|b| **b == 0).count();
            let want = base.map_or(0, Vec::len);
            self.wrong(format!(
                "{path}: wrong bytes, {} of {want}, {zeroes} of them zero",
                data.len()
            ));
        }
        if let Err(e) = read {
            self.errors.push(format!("{path}: {e}"));
        }
        self.tree.files.insert(path.to_string(), data);
    }
}

fn damage(root: &str) -> Damage {
    api::damage(root.to_string()).unwrap_or_else(|e| panic!("{e}"))
}

/// A walk's outcome and what was known of the damage before the close.
struct Seen {
    tree: Tree,
    wrong: Wrong,
    errors: Vec<String>,
    damage: Damage,
}

/// The image opened with @patches over it and walked, compared with @base. Err: it does not open.
fn walk(
    image: &Path,
    patches: Vec<Patch>,
    gone_after: Option<usize>,
    reads: &Arc<Mutex<Vec<u64>>>,
    base: Option<&Tree>,
) -> Result<Seen, String> {
    let source = Overlay {
        image: FileSource::open(image).unwrap(),
        patches,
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
        wrong: Wrong::default(),
        errors: Vec::new(),
    };
    walk.dir(format!("{root}:1:4096"), "");
    let damage = damage(&root);
    api::close(root).unwrap_or_else(|e| panic!("{e}"));
    Ok(Seen {
        tree: walk.tree,
        wrong: walk.wrong,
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
    let seen = walk(image, patches, None, &reads, None).unwrap_or_else(|e| panic!("{name}: {e}"));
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
/// @source, a file perhaps cut short; how much of it depends on when the kill came.
fn check_unclean(image: &Path, source: &Path) {
    let bytes = std::fs::read(image).unwrap();
    let sb = cast_plain::<SbHead>(&bytes[SB_AT..]).unwrap();
    assert!(!sb.clean(), "unclean: its superblock says clean");
    let seen = walk(image, Vec::new(), None, &Arc::default(), None)
        .unwrap_or_else(|e| panic!("unclean: {e}"));
    assert!(seen.errors.is_empty(), "unclean: {:?}", seen.errors);
    assert_eq!(seen.damage, Damage::default(), "unclean: undamaged");
    assert!(!seen.tree.files.is_empty(), "unclean: no file in it");
    for (path, data) in &seen.tree.files {
        let want = std::fs::read(source.join(&path[1..])).unwrap_or_else(|e| panic!("{path}: {e}"));
        assert!(want.starts_with(data), "unclean: {path}");
    }
    println!(
        "damage: unclean: ok: undamaged, {} files, no damage shown",
        seen.tree.files.len()
    );
}

/// @image's superblocks with @change made and their checksums made again, as patches.
fn superblocks(image: &[u8], change: impl Fn(&mut Sb<Unvalidated>)) -> Vec<Patch> {
    let layout = &cast_plain::<SbHead>(&image[SB_AT..]).unwrap().layout;
    layout.sb_offset[..layout.nr_superblocks.into()]
        .iter()
        .map(|at| {
            let at = at.get() as usize * SECTOR;
            let len = size_of_val(Sb::<Unvalidated>::from_bytes(&image[at..]).unwrap());
            // The engine's types want their alignment, which a Vec<u8> does not promise.
            let mut room = vec![0u64; len.div_ceil(size_of::<u64>())];
            let bytes = bcachefs_kernel::util::vstructs::plain_bytes_mut(&mut room[..]);
            bytes[..len].copy_from_slice(&image[at..at + len]);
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
    patches: Vec<Patch>,
}

/// One bit of @node of @image flipped.
fn flip(rng: &mut Rng, image: &[u8], node: &Node) -> Case {
    let (from, to) = node.bsets[rng.below(node.bsets.len())];
    let at = from + rng.below(to - from);
    let bit = rng.below(8);
    Case {
        what: format!(
            "{} node at {}, byte {}, bit {bit}",
            name(node),
            node.at,
            at - node.at
        ),
        patches: vec![(at as u64, vec![image[at] ^ 1 << bit])],
    }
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
        // A flip in the bset's length leaves nothing to sum: another is drawn.
        let csum = if offset == 0 {
            BtreeNodeFirstEntry::<Unvalidated>::from_bytes(bytes)
                .ok()
                .filter(|n| size_of_val(*n) == to - from)
                .map(|n| csum_vstruct(None, n.keys.csum_type(), n.keys.nonce(offset), n))
        } else {
            BtreeNodeEntry::<Unvalidated>::from_bytes(bytes)
                .ok()
                .filter(|n| size_of_val(*n) == to - from)
                .map(|n| csum_vstruct(None, n.keys.csum_type(), n.keys.nonce(offset), n))
        };
        let Some(csum) = csum else { continue };
        let sum = [csum.lo.get().to_le_bytes(), csum.hi.get().to_le_bytes()].concat();
        return Case {
            what: format!(
                "{} node at {}, byte {}, bit {bit}, checksum made again",
                name(node),
                node.at,
                at - node.at
            ),
            patches: vec![(at as u64, vec![image[at] ^ 1 << bit]), (from as u64, sum)],
        };
    }
}

fn name(node: &Node) -> &'static str {
    node.btree.name().unwrap_or("?")
}

/// How a case ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum End {
    /// The undamaged image's answers, no damage shown.
    Right,
    /// The undamaged image's answers, damage shown.
    RightKnown,
    /// No wrong answer, but calls that failed.
    Failed,
    /// It did not open.
    Refused,
    /// Wrong answers, the damage known when the first was given.
    WrongKnown,
    /// Wrong answers, the damage known only later in the walk.
    WrongKnownLater,
    /// Wrong answers, the damage not known, but another call failed.
    WrongFailed,
    /// Wrong answers and nothing says so.
    WrongSilent,
    /// The time limit.
    Timeout,
    /// The process died, or the engine panicked.
    Crash,
}

const ENDS: [(End, &str); 10] = [
    (End::Right, "right"),
    (End::RightKnown, "right, damage known"),
    (End::Failed, "a call failed"),
    (End::Refused, "not opened"),
    (End::WrongKnown, "wrong, damage known"),
    (End::WrongKnownLater, "wrong, damage known later"),
    (End::WrongFailed, "wrong, only a call failed"),
    (End::WrongSilent, "WRONG AND SILENT"),
    (End::Timeout, "TIMEOUT"),
    (End::Crash, "CRASH"),
];

fn end_text(end: End) -> &'static str {
    ENDS.iter().find(|(e, _)| *e == end).unwrap().1
}

/// The child: walks the image undamaged, then a case for each line on stdin, the patches as
/// `offset=hex` words, and answers each with a line.
fn child(image: &Path) {
    let reads = Arc::default();
    let base = walk(image, Vec::new(), None, &reads, None)
        .unwrap_or_else(|e| panic!("{e}"))
        .tree;
    println!("\n{TO_PARENT}ready");
    for line in std::io::stdin().lines() {
        let patches = line.unwrap().split(' ').map(parse_patch).collect();
        reads.lock().unwrap().clear();
        let (end, note) = match walk(image, patches, None, &reads, Some(&base)) {
            // A panic in the open; one in a later call ends the walk's own next call.
            Err(e) if e.contains("poisoned") => (End::Crash, e),
            Err(e) => (End::Refused, e),
            Ok(seen) => judge(&seen),
        };
        println!(
            "\n{TO_PARENT}{}\t{}",
            end_text(end),
            note.replace(['\n', '\t'], " ")
        );
        if end == End::Crash {
            return;
        }
    }
}

fn judge(seen: &Seen) -> (End, String) {
    let known = seen.damage.is_damaged();
    let end = match (seen.wrong.count, known, seen.errors.is_empty()) {
        (0, _, false) => End::Failed,
        (0, true, true) => End::RightKnown,
        (0, false, true) => End::Right,
        (_, true, _) if seen.wrong.unknown_then.is_none() => End::WrongKnown,
        (_, true, _) => End::WrongKnownLater,
        (_, false, false) => End::WrongFailed,
        (_, false, true) => End::WrongSilent,
    };
    let mut note = String::new();
    for wrong in [&seen.wrong.unknown_then, &seen.wrong.first]
        .into_iter()
        .flatten()
        .take(1)
    {
        write!(note, "{} wrong: {wrong}; ", seen.wrong.count).unwrap();
    }
    if let Some(e) = seen.errors.first() {
        write!(note, "{} failed: {e}; ", seen.errors.len()).unwrap();
    }
    for origin in [Origin::Recorded, Origin::Found, Origin::Unread] {
        if seen.damage.has(origin) {
            write!(note, "{}; ", seen.damage.line(origin)).unwrap();
        }
    }
    (end, note)
}

fn patch_text((at, bytes): &Patch) -> String {
    let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    format!("{at}={hex}")
}

fn parse_patch(text: &str) -> Patch {
    let (at, hex) = text.split_once('=').unwrap();
    let bytes = (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect();
    (at.parse().unwrap(), bytes)
}

/// A child process for cases on an image, and its answers.
struct Runner {
    child: Child,
    stdin: ChildStdin,
    lines: Receiver<String>,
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

    /// @case's end; the child is of no more use after a timeout or a crash.
    fn run(&mut self, case: &Case) -> (End, String) {
        let words: Vec<String> = case.patches.iter().map(patch_text).collect();
        writeln!(self.stdin, "{}", words.join(" ")).unwrap();
        match self.lines.recv_timeout(CASE_LIMIT) {
            Ok(line) => {
                let (end, note) = line.split_once('\t').unwrap();
                let end = ENDS.iter().find(|(_, text)| *text == end).unwrap().0;
                (end, note.to_string())
            }
            Err(RecvTimeoutError::Timeout) => (End::Timeout, format!("over {CASE_LIMIT:?}")),
            Err(RecvTimeoutError::Disconnected) => (End::Crash, "the process died".into()),
        }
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

/// @cases run on @image and counted, each that is not plainly right or refused printed.
fn run(name: &str, image: &Path, cases: &[Case], total: &mut Counts) {
    let start = Instant::now();
    let mut counts = Counts::new();
    let mut runner = None;
    for case in cases {
        let (end, note) = runner.get_or_insert_with(|| Runner::start(image)).run(case);
        if matches!(end, End::Timeout | End::Crash) {
            runner = None;
        }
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
    check_unclean(&unclean, &unclean_tree);

    let recorded = superblocks(&smoke_bytes, |sb| sb.set_has_errors(true));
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
    let seen = walk(&smoke, Vec::new(), Some(half), &Arc::default(), None).unwrap();
    assert!(!seen.errors.is_empty(), "unplugged and nothing failed");
    assert!(!seen.damage.is_damaged(), "unplugged: {:?}", seen.damage);
    println!("damage: unplugged at read {half}: ok: no damage shown");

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
        run(&name, &smoke, &pick(SMOKE_FLIPS, flip), &mut flips);
        let name = format!("{name}, checksum made again");
        run(&name, &smoke, &pick(SMOKE_REMADE, remade), &mut sums);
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
        run(&name, &many, &cases, &mut flips);
    }

    let n = |counts: &Counts, end| counts.get(&end).copied().unwrap_or(0);
    let mut fail = false;
    for (end, why) in [
        (End::WrongSilent, "a wrong answer and nothing said so"),
        (End::Crash, "a crash"),
    ] {
        if n(&flips, end) > 0 {
            println!("damage: FAIL: {} times {why}", n(&flips, end));
            fail = true;
        }
    }
    if n(&flips, End::WrongKnown) == 0 {
        println!("damage: FAIL: no flip gave a wrong answer with the damage known: nothing tested");
        fail = true;
    }
    if n(&sums, End::Crash) > 0 {
        println!(
            "damage: FAIL: {} crashes, checksum made again",
            n(&sums, End::Crash)
        );
        fail = true;
    }
    if fail {
        return ExitCode::FAILURE;
    }
    println!(
        "damage: rule: ok: {} flips, {} wrong answers, each with the damage known or a call \
         failed; {} timeouts; checksum made again (not judged): {} cases, {} wrong and silent, \
         {} timeouts",
        flips.values().sum::<usize>(),
        n(&flips, End::WrongKnown) + n(&flips, End::WrongKnownLater) + n(&flips, End::WrongFailed),
        n(&flips, End::Timeout),
        sums.values().sum::<usize>(),
        n(&sums, End::WrongSilent),
        n(&sums, End::Timeout)
    );
    println!("damage: passed");
    ExitCode::SUCCESS
}
