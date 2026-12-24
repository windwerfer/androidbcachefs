// SPDX-License-Identifier: GPL-2.0-only
//! The smoke tests' read of a bcachefs image (roadmap goals 2 and 3), shared by tools/host-smoke
//! and tools/android-smoke: open the image read-only as a tools/fs-read `Volume`, from a block
//! source ([`read_source`]) or by its path ([`read_image`]), check that every descriptor on it is
//! read-only (on an image file; a USB device's guard is its source's), and walk every directory
//! from the root, handing each entry and what the engine reads for it to a [`Visit`]; then check
//! that the engine wrote nothing. A file's data is read as the visitor pulls it, a
//! piece at a time into one buffer, so a walk's memory does not depend on file sizes. [`Manifest`]
//! turns a walk into the manifest of scripts/tree-manifest.py.

use std::collections::HashSet;
use std::ffi::OsStr;
use std::fs;
use std::io::ErrorKind;
use std::os::unix::fs::MetadataExt;
use std::path::Path;

use abfs_fs_read::{Kind, MAX_IO_SIZE, SubvolInum, Volume};

mod manifest;

pub use abfs_fs_read::{NamedSource, init};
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

/// The error of an engine read for the entry at @path.
fn at(path: &Path, e: abfs_fs_read::Error) -> String {
    format!("{}: {e}", path.display())
}

/// The deepest directory a walk descends into: it recurses once per level.
const MAX_DEPTH: usize = 256;

/// A regular file's data, in pieces of at most the engine's largest IO, all read into the walk's
/// one buffer: what a walk holds of a file does not depend on its size.
pub struct FileData<'b> {
    vol: &'b mut Volume,
    inum: SubvolInum,
    size: u64,
    path: &'b Path,
    buf: &'b mut [u8],
    pos: u64,
}

impl FileData<'_> {
    /// The file's size in bytes, as its inode gives it: what the pieces add up to.
    pub fn size(&self) -> u64 {
        self.size
    }

    /// The next piece of the file, in order from offset 0; None after the last one. A piece is
    /// valid until the next call. A file that ends before its size says is an error.
    pub fn next_chunk(&mut self) -> Result<Option<&[u8]>> {
        let left = self.size - self.pos;
        if left == 0 {
            return Ok(None);
        }
        let want = left.min(MAX_IO_SIZE as u64) as usize;
        let n = self
            .vol
            .read_at(self.inum, self.pos, &mut self.buf[..want])
            .map_err(|e| at(self.path, e))?;
        if n != want {
            return Err(format!(
                "{}: {n} bytes at {}, not {want}",
                self.path.display(),
                self.pos
            ));
        }
        self.pos += want as u64;
        Ok(Some(&self.buf[..want]))
    }
}

/// The walk's state: the volume, its one read buffer, the directories walked so far and the
/// visitor.
struct Walk<'f, V> {
    vol: &'f mut Volume,
    buf: &'f mut [u8],
    seen: HashSet<SubvolInum>,
    visit: &'f mut V,
}

impl<V: Visit> Walk<'_, V> {
    /// Directory @dir (at @rel below the root), recursively. A directory has one parent, so
    /// meeting one twice (a cycle in a corrupt image) is an error, as is nesting deeper than
    /// [`MAX_DEPTH`].
    fn dir(&mut self, dir: SubvolInum, rel: &Path) -> Result<()> {
        if !self.seen.insert(dir) {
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
        let entries = self.vol.read_dir(dir).map_err(|e| at(rel, e))?;
        for entry in entries {
            let rel = rel.join(&entry.name);
            let stat = self.vol.stat(entry.inum).map_err(|e| at(&rel, e))?;
            match stat.kind {
                Kind::Dir => {
                    self.visit.entry(&rel, Entry::Dir)?;
                    self.dir(entry.inum, &rel)?;
                }
                Kind::File => {
                    let mut data = FileData {
                        vol: &mut *self.vol,
                        inum: entry.inum,
                        size: stat.size,
                        path: &rel,
                        buf: &mut *self.buf,
                        pos: 0,
                    };
                    self.visit.entry(&rel, Entry::File(&mut data))?;
                }
                Kind::Symlink => {
                    let target = self.vol.read_link(entry.inum).map_err(|e| at(&rel, e))?;
                    self.visit.entry(&rel, Entry::Symlink(&target))?;
                }
                Kind::Other => {
                    return Err(format!(
                        "{}: unexpected file type, mode {:o}",
                        rel.display(),
                        stat.mode
                    ));
                }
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

/// @vol's walk from the root into @visit, after checking every descriptor on the image (@label,
/// the file @identity, if it is a file) read-only, then a check that the engine wrote nothing;
/// @vol is closed whatever the outcome.
fn walk(
    mut vol: Volume,
    label: &Path,
    identity: Option<(u64, u64)>,
    visit: &mut impl Visit,
) -> Result<()> {
    let checked = match identity {
        Some(identity) => check_image_fds_read_only(label, identity, visit),
        None => Ok(()),
    };
    let walked = checked.and_then(|_| {
        let root = vol.root();
        let mut buf = vec![0; MAX_IO_SIZE];
        Walk {
            vol: &mut vol,
            buf: &mut buf,
            seen: HashSet::new(),
            visit,
        }
        .dir(root, Path::new(""))
    });
    let written = match vol.sectors_written() {
        0 => Ok(()),
        n => Err(format!(
            "{}: the engine wrote {n} sectors to a read-only open",
            label.display()
        )),
    };
    let exited = vol.close().result.map_err(|e| at(label, e));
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
    let fs = abfs_fs_read::open_engine(std::slice::from_ref(dev), passphrase)
        .map_err(|e| e.to_string())?;
    let vol = Volume::new(fs).map_err(|e| e.to_string())?;
    walk(
        vol,
        Path::new(&*dev.name.to_string_lossy()),
        identity,
        visit,
    )
}

/// Read the image file @image through the engine, which opens it by its path itself: walked into
/// @visit and closed. An encrypted image is unlocked by @passphrase. Call [`init`] first.
pub fn read_image(image: &Path, passphrase: Option<&[u8]>, visit: &mut impl Visit) -> Result<()> {
    let meta = fs::metadata(image).map_err(|e| format!("{}: {e}", image.display()))?;
    let fs = abfs_fs_read::open_engine_path(image, passphrase).map_err(|e| e.to_string())?;
    let vol = Volume::new(fs).map_err(|e| e.to_string())?;
    walk(vol, image, Some((meta.dev(), meta.ino())), visit)
}

#[cfg(test)]
mod tests;
