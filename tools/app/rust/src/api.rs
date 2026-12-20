// SPDX-License-Identifier: GPL-2.0-only
//! The library's calls, without JNI: each runs on the engine thread (tools/android-glue's
//! `run`), where the one [`Registry`] lives; the JNI exports (`jni`) wrap them.

use std::cell::RefCell;
use std::ffi::CString;
#[cfg(any(target_os = "android", target_os = "linux"))]
use std::os::fd::BorrowedFd;
use std::sync::{Arc, Mutex};

use abfs_fs_read::NamedSource;

use crate::error::{AppError, Kind, Result};
use crate::registry::Registry;
use crate::rows::{Table, doc_table, root_table};

thread_local! {
    /// The open volumes: used on the engine thread only.
    static REGISTRY: RefCell<Registry> = RefCell::new(Registry::default());
}

/// The last failure of an open, for the status text.
static LAST_ERROR: Mutex<Option<String>> = Mutex::new(None);

/// @f on the registry, on the engine thread; a panic there is `Internal` and poisons the engine.
fn on_engine<T: Send + 'static>(
    f: impl FnOnce(&mut Registry) -> Result<T> + Send + 'static,
) -> Result<T> {
    abfs_android_glue::run(move || REGISTRY.with_borrow_mut(f))
        .map_err(|e| AppError::new(Kind::Internal, e.to_string()))?
}

/// @result, its error remembered for the status text.
fn remembered<T>(result: Result<T>) -> Result<T> {
    if let Err(e) = &result {
        *LAST_ERROR.lock().unwrap_or_else(|p| p.into_inner()) = Some(e.to_string());
    }
    result
}

/// The filesystem on @dev opened read-only and registered, named @device in its root's summary;
/// its root id.
pub fn open_source(dev: NamedSource, device: String) -> Result<String> {
    remembered(on_engine(move |r| r.open(dev, &device)))
}

/// The USB mass-storage device open on @fd (the caller's, neither kept nor closed: `Usbfs`
/// duplicates it), named by Android's @device: its interface and endpoints found in its
/// descriptors, LUN 0 read as a disk, its filesystem opened and registered; its root id.
#[cfg(any(target_os = "android", target_os = "linux"))]
pub fn open_usb(fd: BorrowedFd<'_>, device: &str) -> Result<String> {
    use abfs_block_source::usb::disk::{InitError, UsbDisk};
    use abfs_block_source::usb::usbfs::{OpenError, Usbfs};
    use bcachefs_kernel::os::block_source::Aligned;

    use crate::error::source_kind;

    let name = format!("usb:{device}");
    let at = |kind, e: &dyn std::fmt::Display| AppError::new(kind, format!("{name}: {e}"));
    let disk = Usbfs::open(fd, &name)
        .map_err(|e| {
            let kind = match e {
                OpenError::Dup(_) | OpenError::Descriptors(_) => Kind::Io,
                OpenError::Interface(_) | OpenError::AltSetting { .. } => Kind::Unsupported,
                OpenError::Disconnect { .. } | OpenError::Claim { .. } => Kind::Refused,
            };
            at(kind, &e)
        })
        .and_then(|transport| {
            UsbDisk::open(transport, &name).map_err(|e| {
                let kind = match &e {
                    InitError::Command { error, .. } => source_kind(error),
                    InitError::Answer { .. } => Kind::Unsupported,
                };
                at(kind, &e)
            })
        })
        .and_then(|disk| Aligned::new(disk).map_err(|e| at(source_kind(&e), &e)));
    let source = remembered(disk)?;
    let dev = NamedSource {
        name: CString::new(name.clone())
            .map_err(|_| AppError::new(Kind::Unsupported, "the USB device's name has a NUL"))?,
        source: Arc::new(source),
    };
    open_source(dev, name)
}

/// The volume @root_id closed and its root removed.
pub fn close(root_id: String) -> Result<()> {
    on_engine(move |r| r.close(&root_id))
}

/// A row per open volume, in @projection (null: the default columns).
pub fn roots(projection: Option<Vec<String>>) -> Result<Table> {
    on_engine(move |r| Ok(root_table(&r.roots(), projection.as_deref())))
}

/// The document @id's row, in @projection.
pub fn document(id: String, projection: Option<Vec<String>>) -> Result<Table> {
    on_engine(move |r| Ok(doc_table(&[r.document(&id)?], projection.as_deref())))
}

/// The rows of the directory @id's entries that are shown, in @projection.
pub fn children(id: String, projection: Option<Vec<String>>) -> Result<Table> {
    on_engine(move |r| Ok(doc_table(&r.children(&id)?, projection.as_deref())))
}

/// `"r"`, the one mode a document opens in (documents-provider.md, *Read-only behaviour*).
pub fn check_mode(mode: &str) -> Result<()> {
    match mode {
        "r" => Ok(()),
        _ => Err(AppError::new(
            Kind::Unsupported,
            format!("mode {mode:?}: documents open read-only, mode \"r\" only"),
        )),
    }
}

/// The regular file @id opened in @mode: its size.
pub fn open(id: String, mode: &str) -> Result<u64> {
    check_mode(mode)?;
    on_engine(move |r| r.size(&id))
}

/// Up to @len bytes of the regular file @id from @offset; fewer only at its end.
pub fn read(id: String, offset: u64, len: usize) -> Result<Vec<u8>> {
    on_engine(move |r| r.read(&id, offset, len))
}

/// The text for the app's screen: every volume, and the last failure to open one.
pub fn status() -> String {
    let mut lines = on_engine(|r| Ok(r.status())).unwrap_or_else(|e| vec![e.to_string()]);
    if lines.is_empty() {
        lines.push("No bcachefs disk is open. Plug in a USB disk and allow access.".to_string());
    }
    if let Some(e) = LAST_ERROR
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .as_ref()
    {
        lines.push(format!("Last failure: {e}"));
    }
    lines.join("\n")
}
