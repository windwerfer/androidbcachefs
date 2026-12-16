// SPDX-License-Identifier: GPL-2.0
//! The smoke tests' read of a bcachefs image (roadmap goals 2 and 3), shared by tools/host-smoke
//! and tools/android-smoke: open the image read-only through the engine, check that every
//! descriptor on it is read-only, and walk every directory from the root, handing each entry and
//! what the engine read for it to a [`Visit`].

use std::collections::HashSet;
use std::ffi::{CString, OsStr};
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::sync::Once;

use bcachefs_kernel::errcode::BchError;
use bcachefs_kernel::fs::{Fs, OpenFs};
use bcachefs_kernel::opts::Opts;
use bcachefs_kernel::os::bio::io_buf;
use bcachefs_kernel::posix::inode::InodeUnpacked;
use bcachefs_kernel::posix::inode_format::BCACHEFS_ROOT_INO;
use bcachefs_kernel::posix::{dirent, inode, str_hash};
use bcachefs_kernel::snapshots::format::BCACHEFS_ROOT_SUBVOL;
use bcachefs_kernel::snapshots::subvolume::SubvolInum;
use bcachefs_kernel::util::alloc::Flags;

// The CLI's read path (bcachefs-tools/src/wrappers/io.rs), reused as it is: the CLI is a binary
// crate, so it cannot be a dependency. Its write() is not used here.
#[allow(dead_code)]
#[path = "../../../bcachefs-tools/src/wrappers/io.rs"]
mod io;

pub type Result<T> = std::result::Result<T, String>;

/// One entry of the tree, with what the engine read for it.
pub enum Entry<'a> {
    Dir,
    File(&'a [u8]),
    Symlink(&'a OsStr),
}

/// What a walk hands its entries to.
pub trait Visit {
    /// A descriptor of this process on the image, read-only (flags from /proc/self/fdinfo).
    fn image_fd(&mut self, fd: &str, flags: u32);

    /// An entry at @rel below the root. A directory comes before its contents; the entries of a
    /// directory come sorted by name.
    fn entry(&mut self, rel: &Path, entry: Entry) -> Result<()>;
}

/// The engine's process-wide set-up, as the CLI's main() does it: RCU, this thread, the IO
/// backend and the shrinker thread. Once per process; later calls do nothing.
pub fn init() {
    static INIT: Once = Once::new();
    INIT.call_once(bcachefs_kernel::os::shrinker::linux_shrinkers_init);
}

fn engine_err(what: &str, path: &Path, e: BchError) -> String {
    format!("{what} {}: {e}", path.display())
}

/// A directory's entries, by the engine's readdir: names only, `.` and `..` are not in it.
struct Names(Vec<Vec<u8>>, u64);

impl dirent::DirEmit for Names {
    fn pos(&self) -> u64 {
        self.1
    }

    fn set_pos(&mut self, pos: u64) {
        self.1 = pos;
    }

    fn emit(&mut self, name: &[u8], _pos: u64, _ino: u64, _d_type: u32) -> bool {
        self.0.push(name.to_vec());
        true
    }
}

/// The largest file a walk reads: it holds a whole file in memory, so a larger size (a corrupt
/// `bi_size`, or a large sparse file) is an error, not an allocation that aborts the process.
const MAX_FILE_BYTES: u64 = 256 << 20;

/// The deepest directory a walk descends into: it recurses once per level.
const MAX_DEPTH: usize = 256;

/// @len bytes of @inum from offset 0, read through the engine in block-aligned pieces of at
/// most the engine's largest IO.
fn read_all(fs: &Fs, inum: SubvolInum, bi: &InodeUnpacked, len: u64, path: &Path) -> Result<Vec<u8>> {
    if len > MAX_FILE_BYTES {
        return Err(format!("{}: size {len} is over the {MAX_FILE_BYTES} bytes a walk reads", path.display()));
    }
    let block = fs.block_bytes();
    let len = usize::try_from(len).map_err(|_| format!("{}: size {len} too large", path.display()))?;
    let mut out = Vec::new();
    out.try_reserve_exact(len).map_err(|e| format!("{}: no memory for {len} bytes: {e}", path.display()))?;
    let mut buf = io_buf(io::MAX_IO_SIZE, Flags::empty())
        .map_err(|_| format!("{}: no memory for a read buffer", path.display()))?;
    while out.len() < len {
        let want = (len - out.len()).min(io::MAX_IO_SIZE);
        let aligned = (want as u64).next_multiple_of(block) as usize;
        io::read(fs, inum, out.len() as u64, bi, &mut buf[..aligned])
            .map_err(|e| engine_err("reading", path, e))?;
        out.extend_from_slice(&buf[..want]);
    }
    Ok(out)
}

/// Directory @dir (at @rel below the root), recursively. @seen holds the directories walked so
/// far: a directory has one parent, so meeting one twice (a cycle in a corrupt image) is an
/// error, as is nesting deeper than [`MAX_DEPTH`].
fn walk(
    fs: &Fs,
    dir: SubvolInum,
    rel: &Path,
    seen: &mut HashSet<(u64, u64)>,
    visit: &mut impl Visit,
) -> Result<()> {
    if !seen.insert((dir.subvol, dir.inum)) {
        return Err(format!("{}: directory {}:{} met twice (a cycle?)", rel.display(), dir.subvol, dir.inum));
    }
    if rel.components().count() > MAX_DEPTH {
        return Err(format!("{}: nested deeper than {MAX_DEPTH} directories", rel.display()));
    }
    let dir_bi = inode::find_by_inum(fs, dir).map_err(|e| engine_err("inode of", rel, e))?;
    let mut hash = str_hash::hash_info_init(fs, &dir_bi).map_err(|e| engine_err("hash info of", rel, e))?;
    let mut names = Names(Vec::new(), 0);
    dirent::readdir(fs, dir, &mut hash, &mut names).map_err(|e| engine_err("readdir", rel, e))?;
    names.0.sort();

    for name in names.0 {
        let name = OsStr::from_bytes(&name);
        let rel = rel.join(name);
        let inum = dirent::lookup(fs, dir, &hash, name).map_err(|e| engine_err("lookup", &rel, e))?;
        let bi = inode::find_by_inum(fs, inum).map_err(|e| engine_err("inode of", &rel, e))?;
        let mode = bi.bi_mode;

        if mode.is_dir() {
            visit.entry(&rel, Entry::Dir)?;
            walk(fs, inum, &rel, seen, visit)?;
        } else if mode.is_reg() {
            let data = read_all(fs, inum, &bi, bi.bi_size, &rel)?;
            visit.entry(&rel, Entry::File(&data))?;
        } else if mode.is_lnk() {
            // As the CLI's readlink: the target is the file's data, up to a NUL or its size.
            let data = read_all(fs, inum, &bi, bi.bi_size, &rel)?;
            let end = data.iter().position(|&b| b == 0).unwrap_or(data.len());
            visit.entry(&rel, Entry::Symlink(OsStr::from_bytes(&data[..end])))?;
        } else {
            return Err(format!("{}: unexpected file type, mode {:o}", rel.display(), mode.0));
        }
    }
    Ok(())
}

/// Every descriptor this process holds on @image, from /proc/self, matched by device and inode:
/// each must be read-only. None is an error, as the check would prove nothing.
fn check_image_fds_read_only(image: &Path, visit: &mut impl Visit) -> Result<()> {
    const O_ACCMODE: u32 = 0o3;
    const O_RDONLY: u32 = 0o0;
    let meta = fs::metadata(image).map_err(|e| format!("{}: {e}", image.display()))?;
    let fds = fs::read_dir("/proc/self/fd").map_err(|e| format!("/proc/self/fd: {e}"))?;
    let mut found = 0;
    for fd in fds {
        let fd = fd.map_err(|e| format!("/proc/self/fd: {e}"))?.file_name();
        // A descriptor closed since the listing (read_dir's own) is not there any more.
        let Ok(target) = fs::metadata(Path::new("/proc/self/fd").join(&fd)) else { continue };
        if (target.dev(), target.ino()) != (meta.dev(), meta.ino()) {
            continue;
        }
        let info_path = Path::new("/proc/self/fdinfo").join(&fd);
        let info = fs::read_to_string(&info_path).map_err(|e| format!("{}: {e}", info_path.display()))?;
        let flags = info.lines().find_map(|l| l.strip_prefix("flags:"))
            .and_then(|f| u32::from_str_radix(f.trim(), 8).ok())
            .ok_or_else(|| format!("{}: no flags line", info_path.display()))?;
        let fd = fd.to_string_lossy();
        if flags & O_ACCMODE != O_RDONLY {
            return Err(format!("image fd {fd} is open for writing (flags 0o{flags:o})"));
        }
        visit.image_fd(&fd, flags);
        found += 1;
    }
    if found == 0 {
        return Err(format!("no descriptor open on {}", image.display()));
    }
    Ok(())
}

/// Open @image read-only through the engine, check its descriptors, walk it into @visit and close
/// it. Call [`init`] first.
pub fn read_image(image: &Path, visit: &mut impl Visit) -> Result<()> {
    // Read-only: nochanges opens the image O_RDONLY and issues no writes, journal replay included.
    let mut opts = Opts::default();
    opts.set_read_only(true);
    opts.set_nochanges(true);

    let dev = CString::new(image.as_os_str().as_bytes()).map_err(|_| "image path has a NUL".to_string())?;
    let fs = OpenFs::open([dev.as_c_str()].into_iter(), &mut opts, None)
        .map_err(|e| engine_err("opening", image, e))?;

    let root = SubvolInum { subvol: BCACHEFS_ROOT_SUBVOL.into(), inum: BCACHEFS_ROOT_INO.into() };
    let walked = check_image_fds_read_only(image, visit).and_then(|_| walk(&fs, root, Path::new(""), &mut HashSet::new(), visit));
    let exited = fs.exit().map_err(|e| engine_err("closing", image, e));
    walked.and(exited)
}
