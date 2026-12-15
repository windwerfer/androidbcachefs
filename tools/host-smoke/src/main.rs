// SPDX-License-Identifier: GPL-2.0
//! Host smoke test (roadmap goal 2): open a bcachefs image file read-only through the engine,
//! walk every directory from the root, and copy each entry out to OUTDIR: directories as
//! directories, regular files with the bytes the engine reads, symlinks with their target.
//! scripts/host-smoke.sh compares the copy with the image's manifest. Prints one line per entry.
//!
//! usage: abfs-host-smoke IMAGE OUTDIR

use std::ffi::{CString, OsStr};
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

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

type Result<T> = std::result::Result<T, String>;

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

/// @len bytes of @inum from offset 0, read through the engine in block-aligned pieces of at
/// most the engine's largest IO.
fn read_all(fs: &Fs, inum: SubvolInum, bi: &InodeUnpacked, len: u64, path: &Path) -> Result<Vec<u8>> {
    let block = fs.block_bytes();
    let len = usize::try_from(len).map_err(|_| format!("{}: size {len} too large", path.display()))?;
    let mut out = Vec::with_capacity(len);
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

/// Copy directory @dir (at @rel below the root) out to @out, recursively.
fn walk(fs: &Fs, dir: SubvolInum, rel: &Path, out: &Path) -> Result<()> {
    let dir_bi = inode::find_by_inum(fs, dir).map_err(|e| engine_err("inode of", rel, e))?;
    let mut hash = str_hash::hash_info_init(fs, &dir_bi).map_err(|e| engine_err("hash info of", rel, e))?;
    let mut names = Names(Vec::new(), 0);
    dirent::readdir(fs, dir, &mut hash, &mut names).map_err(|e| engine_err("readdir", rel, e))?;
    names.0.sort();

    for name in names.0 {
        let name = OsStr::from_bytes(&name);
        let rel = rel.join(name);
        let dst = out.join(&rel);
        let inum = dirent::lookup(fs, dir, &hash, name).map_err(|e| engine_err("lookup", &rel, e))?;
        let bi = inode::find_by_inum(fs, inum).map_err(|e| engine_err("inode of", &rel, e))?;
        let mode = bi.bi_mode;

        if mode.is_dir() {
            println!("d\t-\t{}", rel.display());
            fs::create_dir(&dst).map_err(|e| format!("mkdir {}: {e}", dst.display()))?;
            walk(fs, inum, &rel, out)?;
        } else if mode.is_reg() {
            let data = read_all(fs, inum, &bi, bi.bi_size, &rel)?;
            println!("f\t{}\t{}", data.len(), rel.display());
            fs::write(&dst, &data).map_err(|e| format!("writing {}: {e}", dst.display()))?;
        } else if mode.is_lnk() {
            // As the CLI's readlink: the target is the file's data, up to a NUL or its size.
            let data = read_all(fs, inum, &bi, bi.bi_size, &rel)?;
            let end = data.iter().position(|&b| b == 0).unwrap_or(data.len());
            let target = OsStr::from_bytes(&data[..end]);
            println!("l\t{}\t{} -> {}", end, rel.display(), Path::new(target).display());
            std::os::unix::fs::symlink(target, &dst).map_err(|e| format!("symlink {}: {e}", dst.display()))?;
        } else {
            return Err(format!("{}: unexpected file type, mode {:o}", rel.display(), mode.0));
        }
    }
    Ok(())
}

/// Every descriptor this process holds on @image, from /proc/self: each must be read-only.
/// Returns how many there are; none is an error, as the check would prove nothing.
fn check_image_fds_read_only(image: &Path) -> Result<usize> {
    const O_ACCMODE: u32 = 0o3;
    const O_RDONLY: u32 = 0o0;
    let image = fs::canonicalize(image).map_err(|e| format!("{}: {e}", image.display()))?;
    let fds = fs::read_dir("/proc/self/fd").map_err(|e| format!("/proc/self/fd: {e}"))?;
    let mut found = 0;
    for fd in fds {
        let fd = fd.map_err(|e| format!("/proc/self/fd: {e}"))?.file_name();
        // A descriptor closed since the listing (read_dir's own) has no link any more.
        let Ok(target) = fs::read_link(Path::new("/proc/self/fd").join(&fd)) else { continue };
        if target != image {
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
        println!("# image fd {fd}: read-only (flags 0o{flags:o})");
        found += 1;
    }
    if found == 0 {
        return Err(format!("no descriptor open on {}", image.display()));
    }
    Ok(found)
}

fn run(image: &Path, out: &Path) -> Result<()> {
    if out.exists() {
        return Err(format!("{} exists; give a new directory", out.display()));
    }
    fs::create_dir_all(out).map_err(|e| format!("mkdir {}: {e}", out.display()))?;

    // Read-only: nochanges opens the image O_RDONLY and issues no writes, journal replay included.
    let mut opts = Opts::default();
    opts.set_read_only(true);
    opts.set_nochanges(true);

    let dev = CString::new(image.as_os_str().as_bytes()).map_err(|_| "image path has a NUL".to_string())?;
    let fs = OpenFs::open([dev.as_c_str()].into_iter(), &mut opts, None)
        .map_err(|e| engine_err("opening", image, e))?;

    let root = SubvolInum { subvol: BCACHEFS_ROOT_SUBVOL.into(), inum: BCACHEFS_ROOT_INO.into() };
    let walked = check_image_fds_read_only(image).and_then(|_| walk(&fs, root, Path::new(""), out));
    let exited = fs.exit().map_err(|e| engine_err("closing", image, e));
    walked.and(exited)
}

fn main() -> ExitCode {
    let args: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    let [image, out] = args.as_slice() else {
        eprintln!("usage: abfs-host-smoke IMAGE OUTDIR");
        return ExitCode::from(2);
    };

    // As the CLI's main(): RCU, this thread, the IO backend and the shrinker thread.
    bcachefs_kernel::os::shrinker::linux_shrinkers_init();

    match run(image, out) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("abfs-host-smoke: {e}");
            ExitCode::FAILURE
        }
    }
}
