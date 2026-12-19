// SPDX-License-Identifier: GPL-2.0-only
//! `FileSource`: a regular file, opened read-only, read by `pread` at any offset.

use std::fmt;
use std::fs::{self, File};
use std::io;
use std::os::unix::fs::{FileExt, MetadataExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use bcachefs_kernel::os::block_source::{
    BlockSource, IoCause, SourceError, check_geometry, check_range,
};
use bcachefs_kernel::util::errno::Errno;

/// The logical block a file reports: `pread` reads any range, so the smallest the engine takes.
const FILE_BLOCK_BYTES: u32 = 512;

/// Why a file could not be made a source.
#[derive(Debug)]
pub enum OpenError {
    /// The path could not be looked at or opened.
    Io(PathBuf, io::Error),
    /// Not a regular file: a directory, a device node, a FIFO, a socket.
    NotRegularFile(PathBuf),
    /// Its size is no source's: an empty file.
    Geometry(PathBuf, SourceError),
}

impl fmt::Display for OpenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            OpenError::Io(path, e) => write!(f, "{}: {e}", path.display()),
            OpenError::NotRegularFile(path) => write!(
                f,
                "{}: not a regular file; only image files are read",
                path.display()
            ),
            OpenError::Geometry(path, e) => {
                write!(f, "{}: not a block source: {e}", path.display())
            }
        }
    }
}

impl std::error::Error for OpenError {}

/// A regular file, read-only. Its size is the one it had when it was opened; a file that shrinks
/// since gives `Io(Short)` past its new end.
pub struct FileSource {
    path: PathBuf,
    file: File,
    size: u64,
    identity: (u64, u64),
    gone: AtomicBool,
}

impl FileSource {
    /// @path opened read-only (`O_RDONLY | O_CLOEXEC`, std's `File::open`), if it is a regular
    /// file. It is looked at before the open, so a device node or a FIFO is never opened, and
    /// again after, through the descriptor, in case it was swapped in between.
    pub fn open(path: &Path) -> Result<FileSource, OpenError> {
        let io_err = |e| OpenError::Io(path.to_owned(), e);
        if !fs::metadata(path).map_err(io_err)?.is_file() {
            return Err(OpenError::NotRegularFile(path.to_owned()));
        }
        let file = File::open(path).map_err(io_err)?;
        let meta = file.metadata().map_err(io_err)?;
        if !meta.is_file() {
            return Err(OpenError::NotRegularFile(path.to_owned()));
        }
        let size = meta.len();
        check_geometry(size, FILE_BLOCK_BYTES)
            .map_err(|e| OpenError::Geometry(path.to_owned(), e))?;
        Ok(FileSource {
            path: path.to_owned(),
            file,
            size,
            identity: (meta.dev(), meta.ino()),
            gone: AtomicBool::new(false),
        })
    }

    /// The file behind this process's descriptor @fd, opened again read-only through
    /// `/proc/self/fd` (decision 2026-12-17, D7): @fd stays the caller's, untouched.
    pub fn from_fd(fd: i32) -> Result<FileSource, OpenError> {
        FileSource::open(&PathBuf::from(format!("/proc/self/fd/{fd}")))
    }

    /// The file's device and inode, as `stat` gives them: what finds this source's descriptor in
    /// `/proc/self/fd`.
    pub fn identity(&self) -> (u64, u64) {
        self.identity
    }

    /// The error of a failed `pread`, said once here: the engine sees only its errno. A file
    /// whose medium went away (`ENODEV`, `ENXIO`) is gone for good; an error std gives without an
    /// OS number is `EIO`.
    fn failed(&self, offset: u64, e: io::Error) -> SourceError {
        let gone = [Errno::ENODEV, Errno::ENXIO].map(|n| i32::from(n.get()));
        let err = match e.raw_os_error() {
            Some(n) if gone.contains(&n) => {
                self.gone.store(true, Ordering::Relaxed);
                SourceError::Gone
            }
            Some(n) => SourceError::Io(IoCause::Os(n)),
            None => SourceError::Io(IoCause::Os(Errno::EIO.get().into())),
        };
        self.read_error(offset, err, Some(&e))
    }

    /// @err of a read at @offset, said on stderr with the path and the OS error, if any, behind
    /// it; the one place a read error is printed.
    fn read_error(&self, offset: u64, err: SourceError, os: Option<&io::Error>) -> SourceError {
        match os {
            Some(e) => eprintln!("{}: read at {offset}: {err} ({e})", self.path.display()),
            None => eprintln!("{}: read at {offset}: {err}", self.path.display()),
        }
        err
    }
}

impl BlockSource for FileSource {
    fn size(&self) -> u64 {
        self.size
    }

    fn logical_block_size(&self) -> u32 {
        FILE_BLOCK_BYTES
    }

    fn read_at(&self, offset: u64, buf: &mut [u8]) -> Result<(), SourceError> {
        if self.gone.load(Ordering::Relaxed) {
            return Err(SourceError::Gone);
        }
        check_range(self.size, offset, buf.len())?;
        let mut done = 0;
        while done < buf.len() {
            // in range: check_range() saw @offset + the whole length fit in a u64
            match self.file.read_at(&mut buf[done..], offset + done as u64) {
                Ok(0) => {
                    let err = SourceError::Io(IoCause::Short { done: done as u64 });
                    return Err(self.read_error(offset, err, None));
                }
                Ok(n) => done += n,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => return Err(self.failed(offset, e)),
            }
        }
        Ok(())
    }
}

#[cfg(test)]
pub(crate) mod tests;
