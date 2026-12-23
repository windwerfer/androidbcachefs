// SPDX-License-Identifier: GPL-2.0-only
//! The error kinds of jni-boundary.md (*Errors*): what failed, as a kind and a message.

use std::fmt;

use abfs_fs_read::{Doubt, DoubtKind};
use bcachefs_kernel::os::block_source::SourceError;
use bcachefs_kernel::util::errno::Errno;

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
    /// Something of the file is missing or wrong.
    Damaged,
    /// The file looks whole, but what leads to it failed its checksum.
    Unverified,
    /// Whether the file is whole is not known: something on the way to it could not be read.
    Unread,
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

    /// The refusal of the document @id for @doubt.
    pub fn doubted(id: &str, doubt: &Doubt) -> AppError {
        let kind = match doubt.kind {
            DoubtKind::Damaged => Kind::Damaged,
            DoubtKind::Unverified => Kind::Unverified,
            DoubtKind::Unread => Kind::Unread,
        };
        AppError::new(kind, format!("{id}: {}", doubt.why))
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
    let is = |e: Errno| errno == i32::from(e.get());
    match errno {
        _ if is(Errno::ENOENT) => Kind::NotFound,
        _ if is(Errno::ENOTDIR) => Kind::NotADirectory,
        _ if is(Errno::ENODEV) || is(Errno::ENXIO) => Kind::Gone,
        _ if is(Errno::EACCES) => Kind::Refused,
        _ if is(Errno::ETIMEDOUT) => Kind::Timeout,
        _ if is(Errno::ENOKEY) => Kind::KeyNeeded,
        _ if is(Errno::EOPNOTSUPP) => Kind::Unsupported,
        _ if is(Errno::ENOMEM) => Kind::Internal,
        _ => Kind::Io,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bcachefs_kernel::os::block_source::IoCause;

    #[test]
    fn errnos_and_source_errors_have_their_kinds() {
        let errnos = [
            (Errno::ENOENT, Kind::NotFound),
            (Errno::ENOTDIR, Kind::NotADirectory),
            (Errno::ENODEV, Kind::Gone),
            (Errno::ENXIO, Kind::Gone),
            (Errno::EACCES, Kind::Refused),
            (Errno::ETIMEDOUT, Kind::Timeout),
            (Errno::ENOKEY, Kind::KeyNeeded),
            (Errno::EOPNOTSUPP, Kind::Unsupported),
            (Errno::ENOMEM, Kind::Internal),
            (Errno::EIO, Kind::Io),
            (Errno::EINVAL, Kind::Io),
        ];
        for (errno, kind) in errnos {
            assert_eq!(
                errno_kind(i32::from(errno.get())),
                kind,
                "{:?}",
                errno.name()
            );
        }
        let sources = [
            (
                SourceError::OutOfRange {
                    offset: 0,
                    len: 1,
                    size: 0,
                },
                Kind::OutOfRange,
            ),
            (
                SourceError::Geometry {
                    size: 1,
                    block_size: 512,
                },
                Kind::Geometry,
            ),
            (SourceError::Io(IoCause::Os(5)), Kind::Io),
            (SourceError::Gone, Kind::Gone),
            (SourceError::Timeout, Kind::Timeout),
            (SourceError::Refused, Kind::Refused),
        ];
        for (error, kind) in sources {
            assert_eq!(source_kind(&error), kind, "{error:?}");
        }
        assert_eq!(
            AppError::new(Kind::Gone, "usb:1-1: unplugged").to_string(),
            "Gone: usb:1-1: unplugged"
        );
    }
}
