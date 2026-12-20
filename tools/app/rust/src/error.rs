// SPDX-License-Identifier: GPL-2.0-only
//! The error kinds of jni-boundary.md (*Errors*): what failed, as a kind and a message.

use std::fmt;

use bcachefs_kernel::os::block_source::SourceError;

/// What kind of failure: block-source.md's kinds, then the app's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    OutOfRange,
    Io,
    Gone,
    Timeout,
    Refused,
    Geometry,
    NotFound,
    NotADirectory,
    KeyNeeded,
    /// An on-disk feature, a device or a request this version does not read.
    Unsupported,
    Internal,
}

/// A failure: its kind and what it was.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppError {
    pub kind: Kind,
    pub msg: String,
}

impl AppError {
    pub fn new(kind: Kind, msg: impl Into<String>) -> AppError {
        AppError {
            kind,
            msg: msg.into(),
        }
    }

    /// @e of fs-read: its kind from the engine's errno, @otherwise when the engine gave none.
    pub fn fs(e: &abfs_fs_read::Error, otherwise: Kind) -> AppError {
        let kind = e
            .engine_error()
            .map_or(otherwise, |b| errno_kind(i32::from(b.errno().get())));
        AppError::new(kind, e.to_string())
    }
}

impl fmt::Display for AppError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}: {}", self.kind, self.msg)
    }
}

impl std::error::Error for AppError {}

pub type Result<T> = std::result::Result<T, AppError>;

/// The kind of a block source's error (block-source.md, *Error model*).
pub fn source_kind(e: &SourceError) -> Kind {
    match e {
        SourceError::OutOfRange { .. } => Kind::OutOfRange,
        SourceError::Geometry { .. } => Kind::Geometry,
        SourceError::Io(_) => Kind::Io,
        SourceError::Gone => Kind::Gone,
        SourceError::Timeout => Kind::Timeout,
        SourceError::Refused => Kind::Refused,
    }
}

/// The kind of an errno the engine returned: the engine sees only the block source's errno
/// (block-source.md), so `ENODEV` is `Gone` and `EACCES` is `Refused`; any other is `Io`.
pub fn errno_kind(errno: i32) -> Kind {
    const ENOENT: i32 = 2;
    const EIO: i32 = 5;
    const ENXIO: i32 = 6;
    const ENOMEM: i32 = 12;
    const EACCES: i32 = 13;
    const ENODEV: i32 = 19;
    const ENOTDIR: i32 = 20;
    const EOPNOTSUPP: i32 = 95;
    const ETIMEDOUT: i32 = 110;
    const ENOKEY: i32 = 126;
    match errno {
        ENOENT => Kind::NotFound,
        ENOTDIR => Kind::NotADirectory,
        ENODEV | ENXIO => Kind::Gone,
        EACCES => Kind::Refused,
        ETIMEDOUT => Kind::Timeout,
        ENOKEY => Kind::KeyNeeded,
        EOPNOTSUPP => Kind::Unsupported,
        ENOMEM => Kind::Internal,
        EIO => Kind::Io,
        _ => Kind::Io,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn errnos_and_source_errors_have_their_kinds() {
        assert_eq!(errno_kind(2), Kind::NotFound);
        assert_eq!(errno_kind(19), Kind::Gone);
        assert_eq!(errno_kind(13), Kind::Refused);
        assert_eq!(errno_kind(22), Kind::Io);
        assert_eq!(source_kind(&SourceError::Gone), Kind::Gone);
        assert_eq!(source_kind(&SourceError::Timeout), Kind::Timeout);
        assert_eq!(
            AppError::new(Kind::Gone, "usb:1-1: unplugged").to_string(),
            "Gone: usb:1-1: unplugged"
        );
    }
}
