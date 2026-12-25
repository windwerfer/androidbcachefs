// SPDX-License-Identifier: GPL-2.0-only
//! The error kinds of jni-boundary.md (*Errors*): what failed, as a kind and a message.

use std::fmt;

use abfs_android_glue::{Failure as Stopped, NAMES_LOGGED, Priority, log_apart};
use abfs_fs_read::{Cause, Doubt, DoubtKind};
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
    /// Something of the file is missing or wrong, its data among it.
    Damaged,
    /// The file looks whole, but what leads to it failed its checksum.
    Unverified,
    /// Whether the file is whole is not known: something on the way to it could not be read.
    Unread,
    Internal,
}

impl From<DoubtKind> for Kind {
    fn from(doubt: DoubtKind) -> Kind {
        match doubt {
            DoubtKind::Damaged => Kind::Damaged,
            DoubtKind::Unverified => Kind::Unverified,
            DoubtKind::Unread => Kind::Unread,
        }
    }
}

/// A failure: its kind and what it was.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppError {
    pub kind: Kind,
    /// Of a failed read, finer than @kind: a bad sector is `Io`, as is what is not known. For Rust
    /// only, it does not cross the boundary.
    pub cause: Cause,
    /// It is the refusal of a file of which not all could be checked ([`Doubt::unchecked`]): the option "Open
    /// unverified files too" does not open it, also if it is `Unverified`. For Rust only, as @cause.
    pub unchecked: bool,
    /// It is the refusal of a file that the option would have opened. For Rust only, as @cause.
    pub liftable: bool,
    /// The number of the open of its disk, if the rescue place there has the file and reads it in another way.
    /// For Rust only, as @cause.
    pub place: Option<u64>,
    pub msg: String,
    /// @msg without the names of files and the text of a panic, if it has some.
    unnamed: Option<String>,
}

impl AppError {
    pub fn new(kind: Kind, msg: impl Into<String>) -> AppError {
        AppError {
            kind,
            cause: match kind {
                Kind::Damaged => Cause::Damaged,
                Kind::Gone => Cause::Gone,
                _ => Cause::Other,
            },
            unchecked: kind == Kind::Unread,
            liftable: false,
            place: None,
            msg: msg.into(),
            unnamed: None,
        }
    }

    /// @e of fs-read: its kind from its cause and the engine's errno, @otherwise when the engine gave
    /// none.
    pub fn fs(e: &abfs_fs_read::Error, otherwise: Kind) -> AppError {
        let errno = e.engine_error().map(|b| i32::from(b.errno().get()));
        let cause = e.cause();
        let kind = read_kind(cause, e.device_error(), errno, otherwise);
        AppError {
            cause,
            unnamed: e.unnamed(),
            ..AppError::new(kind, e.to_string())
        }
    }

    /// The same failure as one of @kind.
    pub fn told_as(self, kind: Kind) -> AppError {
        let told = AppError::new(kind, self.msg);
        AppError {
            unnamed: self.unnamed,
            unchecked: self.unchecked || told.unchecked,
            ..told
        }
    }

    /// The same failure, its device being gone.
    pub fn gone(self) -> AppError {
        self.told_as(Kind::Gone)
    }

    /// The same failure, with @more after what it was.
    pub fn and(self, more: &str) -> AppError {
        AppError {
            msg: format!("{}. {more}", self.msg),
            unnamed: self.unnamed.as_ref().map(|u| format!("{u}. {more}")),
            ..self
        }
    }

    /// The same refusal, with @liftable for whether the option would have opened the file.
    pub fn with_liftable(self, liftable: bool) -> AppError {
        AppError { liftable, ..self }
    }

    /// The same failure of a file, with its [`Self::place`].
    pub fn with_place(self, place: Option<u64>) -> AppError {
        AppError { place, ..self }
    }

    /// Whether the rescue place may give something of the file: that is damaged or behind a bad place, its disk
    /// not gone or locked.
    pub fn rescuable(&self) -> bool {
        let lost = matches!(self.kind, Kind::Damaged | Kind::Unread) || self.cause == Cause::Medium;
        self.place.is_some() && lost
    }

    /// What it was, without the names of files.
    pub fn unnamed(&self) -> &str {
        self.unnamed.as_deref().unwrap_or(&self.msg)
    }

    /// Its line in the log: as it is shown, but without the names of files in a release build.
    pub fn logged(&self) -> String {
        self.log_line(NAMES_LOGGED)
    }

    fn log_line(&self, names: bool) -> String {
        let text = if names { &self.msg } else { self.unnamed() };
        format!("{:?}: {text}", self.kind)
    }

    /// It as it is shown, without the names of files and the text of a panic.
    pub fn to_report(&self) -> String {
        self.log_line(false)
    }

    /// Logged as an error, in the log kept for a report as [`Self::to_report`].
    pub fn log(&self) {
        log_apart(Priority::Error, &self.logged(), &self.to_report());
    }

    /// As [`Self::log`], of the call @call, which does not tell it to its caller.
    pub fn log_of(&self, call: &str) {
        let of = |line: String| format!("{call}: {line}");
        log_apart(Priority::Error, &of(self.logged()), &of(self.to_report()));
    }

    /// The refusal of the document @id for @doubt.
    pub fn doubted(id: &str, doubt: &Doubt) -> AppError {
        AppError::of_doubt(doubt, format!("{id}: {}", doubt.why))
    }

    /// The failure @msg that @doubt is the reason of.
    pub fn of_doubt(doubt: &Doubt, msg: impl Into<String>) -> AppError {
        AppError {
            unchecked: doubt.unchecked,
            ..AppError::new(doubt.kind.into(), msg)
        }
    }
}

impl fmt::Display for AppError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}: {}", self.kind, self.msg)
    }
}

impl std::error::Error for AppError {}

impl From<Stopped> for AppError {
    fn from(e: Stopped) -> AppError {
        AppError {
            unnamed: Some(e.unnamed()),
            ..AppError::new(Kind::Internal, e.to_string())
        }
    }
}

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

/// The kind of a failure with this @cause, what the @device said if a read of it failed, and the engine's
/// @errno, @otherwise without one. What is known to be damaged or gone is that, and a device that did
/// not answer or refused is that, whatever the errno, which the engine gives as `EIO`.
fn read_kind(
    cause: Cause,
    device: Option<&SourceError>,
    errno: Option<i32>,
    otherwise: Kind,
) -> Kind {
    match (cause, device) {
        (Cause::Damaged, _) => Kind::Damaged,
        (Cause::Gone, _) => Kind::Gone,
        (_, Some(e @ (SourceError::Timeout | SourceError::Refused))) => source_kind(e),
        _ => errno.map_or(otherwise, errno_kind),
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
    fn the_cause_of_a_failure_wins_over_its_errno() {
        let eio = Some(i32::from(Errno::EIO.get()));
        let enoent = Some(i32::from(Errno::ENOENT.get()));
        let (os, timeout) = (SourceError::Io(IoCause::Os(5)), SourceError::Timeout);
        for (cause, device, errno, kind) in [
            (Cause::Damaged, None, eio, Kind::Damaged),
            (Cause::Damaged, Some(&timeout), eio, Kind::Damaged),
            (Cause::Gone, Some(&SourceError::Gone), eio, Kind::Gone),
            (Cause::Gone, None, enoent, Kind::Gone),
            (Cause::Medium, Some(&os), eio, Kind::Io),
            (Cause::Other, Some(&os), eio, Kind::Io),
            (Cause::Other, Some(&timeout), eio, Kind::Timeout),
            (
                Cause::Other,
                Some(&SourceError::Refused),
                eio,
                Kind::Refused,
            ),
            (Cause::Other, None, enoent, Kind::NotFound),
            (Cause::Damaged, None, None, Kind::Damaged),
            (Cause::Other, None, None, Kind::Internal),
        ] {
            let is = read_kind(cause, device, errno, Kind::Internal);
            assert_eq!(is, kind, "{cause:?}, {device:?}, errno {errno:?}");
        }
        // A kind made without a cause has the one it says.
        for (kind, cause) in [
            (Kind::Damaged, Cause::Damaged),
            (Kind::Gone, Cause::Gone),
            (Kind::Io, Cause::Other),
            (Kind::Unread, Cause::Other),
            (Kind::Unverified, Cause::Other),
        ] {
            assert_eq!(AppError::new(kind, "").cause, cause, "{kind:?}");
        }
        let gone = AppError::new(Kind::Io, "failed").gone();
        assert_eq!((gone.kind, gone.cause), (Kind::Gone, Cause::Gone));
    }

    #[test]
    fn only_a_file_with_something_lost_is_one_for_the_rescue() {
        let medium = AppError {
            cause: Cause::Medium,
            ..AppError::new(Kind::Io, "a bad place")
        };
        let of = |kind| AppError::new(kind, "why");
        for (e, is) in [
            (of(Kind::Damaged), true),
            (of(Kind::Unread), true),
            (medium.clone(), true),
            (of(Kind::Io), false),
            (of(Kind::Unverified), false),
            (of(Kind::Timeout), false),
            (of(Kind::KeyNeeded), false),
            (of(Kind::Gone), false),
            (of(Kind::Damaged).gone(), false),
            (medium.with_place(Some(1)).gone(), false),
        ] {
            assert!(!e.rescuable(), "{e}: the place does not have it");
            assert_eq!(e.with_place(Some(1)).rescuable(), is);
        }
    }

    #[test]
    fn a_refusal_says_whether_all_was_checked_and_reads_the_same() {
        for kind in [DoubtKind::Unread, DoubtKind::Unverified, DoubtKind::Damaged] {
            let [checked, unchecked] = [false, true].map(|unchecked| {
                let doubt = Doubt {
                    unchecked,
                    ..Doubt::new(kind, "why")
                };
                AppError::doubted("id", &doubt)
            });
            assert!(!checked.unchecked && unchecked.unchecked, "{kind:?}");
            assert_eq!(checked.kind, unchecked.kind);
            assert_eq!(checked.to_string(), unchecked.to_string());
            assert!(unchecked.told_as(Kind::Damaged).unchecked, "{kind:?}");
        }
    }

    #[test]
    fn a_name_is_told_and_not_logged_in_a_release_build() {
        let e = AppError {
            unnamed: Some("lookup of an entry in 1:4096".into()),
            ..AppError::new(Kind::Io, "lookup of \"secret\" in 1:4096")
        };
        // Also as another kind, and as that of a device that is gone.
        for e in [e.clone(), e.clone().told_as(Kind::Damaged), e.gone()] {
            let (kind, shown) = (format!("{:?}: ", e.kind), e.to_string());
            assert_eq!(shown, kind.clone() + "lookup of \"secret\" in 1:4096");
            assert_eq!(e.log_line(true), shown);
            assert_eq!(e.log_line(false), kind + "lookup of an entry in 1:4096");
            assert_eq!(e.logged(), e.log_line(NAMES_LOGGED));
        }
        let e = AppError::new(Kind::Gone, "usb:1-1: unplugged");
        assert_eq!(e.log_line(false), "Gone: usb:1-1: unplugged");
        assert_eq!(
            e.and("More.").to_string(),
            "Gone: usb:1-1: unplugged. More."
        );
        let e = AppError {
            unnamed: Some("an entry".into()),
            ..AppError::new(Kind::Unverified, "secret")
        };
        let e = e.and("More.");
        assert_eq!(e.log_line(true), "Unverified: secret. More.");
        assert_eq!(e.log_line(false), "Unverified: an entry. More.");
    }

    #[test]
    fn a_report_never_gets_the_name_of_a_file() {
        let e = AppError {
            unnamed: Some("lookup of an entry in 1:777".into()),
            ..AppError::new(Kind::Io, "lookup of \"private\" in 1:777")
        };
        e.log();
        let kept = abfs_android_glue::kept();
        let of_it = kept.lines().filter(|l| l.text.ends_with("in 1:777"));
        let texts: Vec<&str> = of_it.map(|l| &*l.text).collect();
        assert_eq!(texts, ["Io: lookup of an entry in 1:777"]);
    }

    #[test]
    fn a_report_never_gets_the_text_of_a_panic() {
        let e = AppError::from(Stopped::Panicked(abfs_android_glue::Panic {
            message: "key of private778".into(),
            place: Some("fs/a.rs:778".into()),
        }));
        assert_eq!(e.kind, Kind::Internal);
        assert!(e.to_string().contains("key of private778"), "{e}");
        e.log();
        e.log_of("call778");
        let kept = abfs_android_glue::kept();
        let of_it = kept.lines().filter(|l| l.text.contains("778"));
        let texts: Vec<&str> = of_it.map(|l| &*l.text).collect();
        let line = "Internal: internal error: panic at fs/a.rs:778; \
                    the engine is poisoned, every later call fails";
        assert_eq!(texts, [line.to_string(), format!("call778: {line}")]);
    }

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
