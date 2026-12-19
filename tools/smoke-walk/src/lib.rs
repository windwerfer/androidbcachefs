// SPDX-License-Identifier: GPL-2.0-only
//! The smoke tests' read of a bcachefs image (roadmap goals 2 and 3), shared by tools/host-smoke
//! and tools/android-smoke: open the image read-only through the engine, from a block source
//! ([`read_source`]) or by its path ([`read_image`]), check that every descriptor on it is
//! read-only (on an image file; a USB device's guard is its source's), and walk every directory
//! from the root, handing each entry and what the engine reads for it to a [`Visit`]; then check
//! that the engine wrote nothing. A file's data is read as the visitor pulls it, a
//! piece at a time into one buffer, so a walk's memory does not depend on file sizes. [`Manifest`]
//! turns a walk into the manifest of scripts/tree-manifest.py.

use std::collections::HashSet;
use std::ffi::{CString, OsStr};
use std::fs;
use std::io::ErrorKind;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::sync::Once;

use bcachefs_kernel::errcode::BchError;
use bcachefs_kernel::format::Key;
use bcachefs_kernel::fs::{Fs, OpenFs};
use bcachefs_kernel::opts::OptsGiven;
use bcachefs_kernel::os::bio::io_buf;
use bcachefs_kernel::os::kernel::WRITE;
use bcachefs_kernel::posix::inode::InodeUnpacked;
use bcachefs_kernel::posix::inode_format::BCACHEFS_ROOT_INO;
use bcachefs_kernel::posix::{dirent, inode, str_hash};
use bcachefs_kernel::sb::io::{DevSpec, read_super_dev};
use bcachefs_kernel::snapshots::format::BCACHEFS_ROOT_SUBVOL;
use bcachefs_kernel::snapshots::subvolume::SubvolInum;
use bcachefs_kernel::util::alloc::Flags;

mod manifest;
mod read;

pub use bcachefs_kernel::os::block_source::NamedSource;
pub use manifest::Manifest;

pub type Result<T> = std::result::Result<T, String>;

/// One entry of the tree, with what the engine read for it.
pub enum Entry<'a, 'b> {
    Dir,
    /// A regular file's data, read from the image as the visitor pulls it.
    File(&'a mut FileData<'b>),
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
struct Names {
    names: Vec<Vec<u8>>,
    pos: u64,
}

impl dirent::DirEmit for Names {
    fn pos(&self) -> u64 {
        self.pos
    }

    fn set_pos(&mut self, pos: u64) {
        self.pos = pos;
    }

    fn emit(&mut self, name: &[u8], _pos: u64, _ino: u64, _d_type: dirent::DType) -> bool {
        self.names.push(name.to_vec());
        true
    }
}

/// The longest symlink target a walk reads: Linux's PATH_MAX, the most symlink() takes (with its
/// NUL). A target is read whole, so a larger size (a corrupt `bi_size`) is an error.
const MAX_SYMLINK_BYTES: u64 = 4096;

/// The deepest directory a walk descends into: it recurses once per level.
const MAX_DEPTH: usize = 256;

/// @want bytes of @inum from @offset (a multiple of the block size), read through the engine into
/// @buf, which is at least @want rounded up to a block.
fn read_piece<'b>(
    fs: &Fs,
    inum: SubvolInum,
    bi: &InodeUnpacked,
    offset: u64,
    want: usize,
    buf: &'b mut [u8],
    path: &Path,
) -> Result<&'b [u8]> {
    let aligned = (want as u64).next_multiple_of(fs.block_bytes()) as usize;
    read::read(fs, inum, offset, bi, &mut buf[..aligned])
        .map_err(|e| format!("reading {}: {e}", path.display()))?;
    Ok(&buf[..want])
}

/// A regular file's data, in pieces of at most the engine's largest IO, all read into the walk's
/// one buffer: what a walk holds of a file does not depend on its size.
pub struct FileData<'b> {
    fs: &'b Fs,
    inum: SubvolInum,
    bi: &'b InodeUnpacked,
    path: &'b Path,
    buf: &'b mut [u8],
    pos: u64,
}

impl FileData<'_> {
    /// The file's size in bytes, as its inode gives it: what the pieces add up to.
    pub fn size(&self) -> u64 {
        self.bi.bi_size
    }

    /// The next piece of the file, in order from offset 0; None after the last one. A piece is
    /// valid until the next call.
    pub fn next_chunk(&mut self) -> Result<Option<&[u8]>> {
        let offset = self.pos;
        let left = self.size() - offset;
        if left == 0 {
            return Ok(None);
        }
        let want = left.min(read::MAX_IO_SIZE as u64) as usize;
        self.pos += want as u64;
        read_piece(
            self.fs, self.inum, self.bi, offset, want, self.buf, self.path,
        )
        .map(Some)
    }
}

/// The walk's state: the engine, its one read buffer, the directories walked so far and the
/// visitor.
struct Walk<'f, V> {
    fs: &'f Fs,
    buf: &'f mut [u8],
    seen: HashSet<(u32, u64)>,
    visit: &'f mut V,
}

impl<V: Visit> Walk<'_, V> {
    /// Directory @dir (at @rel below the root), recursively. A directory has one parent, so
    /// meeting one twice (a cycle in a corrupt image) is an error, as is nesting deeper than
    /// [`MAX_DEPTH`].
    fn dir(&mut self, dir: SubvolInum, rel: &Path) -> Result<()> {
        let fs = self.fs;
        if !self.seen.insert((dir.subvol, dir.inum)) {
            return Err(format!(
                "{}: directory {}:{} met twice (a cycle?)",
                rel.display(),
                dir.subvol,
                dir.inum
            ));
        }
        if rel.components().count() > MAX_DEPTH {
            return Err(format!(
                "{}: nested deeper than {MAX_DEPTH} directories",
                rel.display()
            ));
        }
        let dir_bi = inode::find_by_inum(fs, dir).map_err(|e| engine_err("inode of", rel, e))?;
        let mut hash = str_hash::hash_info_init(fs, &dir_bi)
            .map_err(|e| engine_err("hash info of", rel, e))?;
        let mut names = Names {
            names: Vec::new(),
            pos: 0,
        };
        dirent::readdir(fs, dir, &mut hash, &mut names)
            .map_err(|e| engine_err("readdir", rel, e))?;
        names.names.sort();

        for name in names.names {
            let name = OsStr::from_bytes(&name);
            let rel = rel.join(name);
            // Looked up, not readdir's inode: lookup gives the `SubvolInum`, crossing into subvolumes.
            let inum =
                dirent::lookup(fs, dir, &hash, name).map_err(|e| engine_err("lookup", &rel, e))?;
            let bi = inode::find_by_inum(fs, inum).map_err(|e| engine_err("inode of", &rel, e))?;
            let mode = bi.bi_mode;

            if mode.is_dir() {
                self.visit.entry(&rel, Entry::Dir)?;
                self.dir(inum, &rel)?;
            } else if mode.is_reg() {
                let mut data = FileData {
                    fs,
                    inum,
                    bi: &bi,
                    path: &rel,
                    buf: &mut *self.buf,
                    pos: 0,
                };
                self.visit.entry(&rel, Entry::File(&mut data))?;
            } else if mode.is_lnk() {
                let len = bi.bi_size;
                if len > MAX_SYMLINK_BYTES {
                    return Err(format!(
                        "{}: symlink target of {len} bytes is over the {MAX_SYMLINK_BYTES} a walk reads",
                        rel.display()
                    ));
                }
                // As the CLI's readlink: the target is the file's data, up to a NUL or its size.
                let data = read_piece(fs, inum, &bi, 0, len as usize, &mut *self.buf, &rel)?;
                let end = data.iter().position(|&b| b == 0).unwrap_or(data.len());
                self.visit
                    .entry(&rel, Entry::Symlink(OsStr::from_bytes(&data[..end])))?;
            } else {
                return Err(format!(
                    "{}: unexpected file type, mode {:o}",
                    rel.display(),
                    mode.0
                ));
            }
        }
        Ok(())
    }
}

/// The `flags:` line of a /proc/self/fdinfo file @info, octal.
fn fdinfo_flags(info: &str) -> Result<u32> {
    let flags = info
        .lines()
        .find_map(|l| l.strip_prefix("flags:"))
        .ok_or("no flags line")?
        .trim();
    u32::from_str_radix(flags, 8).map_err(|e| format!("flags line {flags:?} does not parse: {e}"))
}

/// Every descriptor this process holds on the image @label, the file with device and inode
/// @identity, from /proc/self: each must be read-only. None is an error, as the check would prove
/// nothing.
fn check_image_fds_read_only(
    label: &Path,
    identity: (u64, u64),
    visit: &mut impl Visit,
) -> Result<()> {
    // Linux uapi, include/uapi/asm-generic/fcntl.h: neither the engine nor a direct dependency
    // exports them.
    const O_ACCMODE: u32 = 0o3;
    const O_RDONLY: u32 = 0o0;
    let fds = fs::read_dir("/proc/self/fd").map_err(|e| format!("/proc/self/fd: {e}"))?;
    let mut found = 0;
    for fd in fds {
        let fd = fd.map_err(|e| format!("/proc/self/fd: {e}"))?.file_name();
        // A descriptor closed since the listing (read_dir's own) is not there any more; any
        // other error fails the check, which would otherwise not see that descriptor.
        let fd_path = Path::new("/proc/self/fd").join(&fd);
        let target = match fs::metadata(&fd_path) {
            Ok(target) => target,
            Err(e) if e.kind() == ErrorKind::NotFound => continue,
            Err(e) => return Err(format!("{}: {e}", fd_path.display())),
        };
        if (target.dev(), target.ino()) != identity {
            continue;
        }
        let info_path = Path::new("/proc/self/fdinfo").join(&fd);
        let info =
            fs::read_to_string(&info_path).map_err(|e| format!("{}: {e}", info_path.display()))?;
        let flags = fdinfo_flags(&info).map_err(|e| format!("{}: {e}", info_path.display()))?;
        let fd = fd.to_string_lossy();
        if flags & O_ACCMODE != O_RDONLY {
            return Err(format!(
                "image fd {fd} is open for writing (flags 0o{flags:o})"
            ));
        }
        visit.image_fd(&fd, flags);
        found += 1;
    }
    if found == 0 {
        return Err(format!("no descriptor open on {}", label.display()));
    }
    Ok(())
}

/// The key that unlocks the encrypted image @label (@dev): derived from @passphrase with the
/// scrypt parameters in its superblock, as `bcachefs unlock` derives it.
fn passphrase_key(
    label: &Path,
    dev: DevSpec<'_>,
    opts: &mut OptsGiven,
    passphrase: &[u8],
) -> Result<Key> {
    let sb = read_super_dev(dev, opts, None)
        .map_err(|e| engine_err("reading the superblock of", label, e))?;
    let crypt = sb.sb().crypt().ok_or_else(|| {
        format!(
            "{}: a passphrase was given, but the image is not encrypted",
            label.display()
        )
    })?;
    crypt
        .derive_passphrase(passphrase)
        .map_err(|e| engine_err("deriving the key of", label, e))
}

/// The engine opened read-only on @devs, the one place its options are made (block-source.md,
/// *Read-only*): `read_only` and `nochanges`, so no write is asked of a device and nothing is
/// written back, journal replay included. An encrypted filesystem is unlocked with the key derived
/// from @passphrase, handed to the engine's open: no keyring is asked (docs/gaps.md G1). @label
/// names the image in errors. Call [`init`] first.
fn open_devs(label: &Path, devs: &[DevSpec<'_>], passphrase: Option<&[u8]>) -> Result<OpenFs> {
    let mut opts = OptsGiven::default();
    opts.set_read_only(true);
    opts.set_nochanges(true);

    let first = *devs
        .first()
        .ok_or_else(|| format!("{}: no device to open", label.display()))?;
    let key = passphrase
        .map(|p| passphrase_key(label, first, &mut opts, p))
        .transpose()?;
    OpenFs::open_devs(devs.iter().copied(), &mut opts, key.as_ref())
        .map_err(|e| engine_err("opening", label, e))
}

/// The engine opened read-only on the block sources @devs, the members of one filesystem; see
/// [`open_devs`]. Call [`init`] first.
pub fn open_engine(devs: &[NamedSource], passphrase: Option<&[u8]>) -> Result<OpenFs> {
    let label = devs
        .first()
        .ok_or("no block source to open")?
        .name
        .to_string_lossy()
        .into_owned();
    let specs: Vec<DevSpec> = devs.iter().map(DevSpec::Source).collect();
    open_devs(Path::new(&label), &specs, passphrase)
}

/// The sectors the engine has written to @fs's devices since it was opened, as it counts them
/// (`io_done`, every data type).
fn sectors_written(fs: &Fs) -> u64 {
    fs.members()
        .map(|ca| ca.io_done.sum().sectors[WRITE].iter().sum::<u64>())
        .sum()
}

/// @fs's walk from the root into @visit, after checking every descriptor on the image (@label,
/// the file @identity, if it is a file) read-only, then a check that the engine wrote nothing;
/// @fs is closed whatever the outcome.
fn walk(
    fs: OpenFs,
    label: &Path,
    identity: Option<(u64, u64)>,
    visit: &mut impl Visit,
) -> Result<()> {
    let root = SubvolInum {
        subvol: BCACHEFS_ROOT_SUBVOL,
        inum: BCACHEFS_ROOT_INO.into(),
    };
    let checked = match identity {
        Some(identity) => check_image_fds_read_only(label, identity, visit),
        None => Ok(()),
    };
    let walked = checked.and_then(|_| {
        let mut buf = io_buf(read::MAX_IO_SIZE, Flags::empty())
            .map_err(|e| format!("a read buffer of {} bytes: {e}", read::MAX_IO_SIZE))?;
        Walk {
            fs: &fs,
            buf: &mut buf[..],
            seen: HashSet::new(),
            visit,
        }
        .dir(root, Path::new(""))
    });
    let written = match sectors_written(&fs) {
        0 => Ok(()),
        n => Err(format!(
            "{}: the engine wrote {n} sectors to a read-only open",
            label.display()
        )),
    };
    let exited = fs.exit().map_err(|e| engine_err("closing", label, e));
    walked.and(written).and(exited)
}

/// Read the image @dev, a block source on the file with device and inode @identity (its
/// descriptors are checked read-only), through the engine: walked into @visit and closed. With no
/// @identity, a source on no file (a USB device through usbfs, whose descriptor is open for
/// writing as usbfs needs), no descriptor is checked: that source's read-only guard is its own
/// (block-source.md, *Read-only*). An encrypted image is unlocked by @passphrase. Call [`init`]
/// first.
pub fn read_source(
    dev: &NamedSource,
    identity: Option<(u64, u64)>,
    passphrase: Option<&[u8]>,
    visit: &mut impl Visit,
) -> Result<()> {
    let fs = open_engine(std::slice::from_ref(dev), passphrase)?;
    walk(fs, Path::new(&*dev.name.to_string_lossy()), identity, visit)
}

/// Read the image file @image through the engine, which opens it by its path itself: walked into
/// @visit and closed. An encrypted image is unlocked by @passphrase. Call [`init`] first.
pub fn read_image(image: &Path, passphrase: Option<&[u8]>, visit: &mut impl Visit) -> Result<()> {
    let dev = CString::new(image.as_os_str().as_bytes())
        .map_err(|_| "image path has a NUL".to_string())?;
    let meta = fs::metadata(image).map_err(|e| format!("{}: {e}", image.display()))?;
    let fs = open_devs(image, &[DevSpec::Path(&dev)], passphrase)?;
    walk(fs, image, Some((meta.dev(), meta.ino())), visit)
}

#[cfg(test)]
mod tests;
