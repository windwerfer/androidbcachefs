// SPDX-License-Identifier: GPL-2.0-only
//! The Android smoke test's native library (roadmap goal 3). The JNI call
//! `org.androidbcachefs.smoke.SmokeActivity.runSmoke(filesDir)`: open `smoke.img` in the app's
//! files directory read-only, read it through the engine from a block source (tools/block-source's
//! `FileSource`; the walk of tools/smoke-walk, as tools/host-smoke), write the tree's manifest (the
//! format of scripts/tree-manifest.py) to `result.manifest` or the error to `result.error`, log
//! both to logcat under `abfs-smoke`, and return the text for the screen. scripts/android-smoke.sh
//! reads those files and lines; nothing is judged here. The USB mode (plan-goal5 S5,
//! scripts/usb-smoke.sh): `runUsbSmoke(filesDir, fd, device, walks)` reads a USB stick the same
//! way, through `Aligned<UsbDisk<Usbfs>>` on the `UsbDeviceConnection`'s descriptor, walked
//! @walks times (each walk's time logged), and `usbNotOpened` writes why no stick was opened.
//! Every failure becomes text; no exception is thrown and nothing unwinds into the JVM. The engine
//! thread, the poison after a panic and logcat (with the process's stderr, gap G22) are
//! tools/android-glue's.

use std::ffi::{CStr, CString};
use std::fs::{self, File};
use std::os::fd::{AsRawFd, BorrowedFd, RawFd};
use std::panic::AssertUnwindSafe;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use abfs_android_glue::jni::{from_java, to_java};
use abfs_android_glue::{Priority, caught, log, log_error};
use abfs_block_source::FileSource;
use abfs_block_source::usb::disk::UsbDisk;
use abfs_block_source::usb::usbfs::Usbfs;
use abfs_smoke_walk::{Entry, Manifest, NamedSource, Result, Visit};
use bcachefs_kernel::os::block_source::Aligned;
use jni_sys::{JNI_TRUE, JNIEnv, jboolean, jclass, jint, jstring};

/// The logcat tag scripts/android-smoke.sh filters on.
const TAG: &CStr = c"abfs-smoke";
/// In the app's files directory: the image scripts/android-smoke.sh puts there, and the two
/// results it waits for.
const IMAGE: &str = "smoke.img";
const RESULT: &str = "result.manifest";
const ERROR: &str = "result.error";
/// The files directory, as [`from_java`] names it in errors.
const FILES_DIR: &str = "files directory";

/// The smoke test in @dir: read [`IMAGE`], write the outcome, log it; returns the text for the
/// screen.
fn run_smoke(dir: &Path) -> String {
    finish(dir, read_image_in(dir))
}

/// The USB mode in @dir: the stick open on @fd (the caller's, neither kept nor closed), named by
/// Android's @device, read @walks times; the outcome written and logged as [`run_smoke`]'s.
fn run_usb_smoke(dir: &Path, fd: BorrowedFd<'_>, device: &str, walks: jint) -> String {
    let read = u32::try_from(walks)
        .ok()
        .filter(|&n| n > 0)
        .ok_or_else(|| format!("usb: {walks} walks asked, at least 1 needed"))
        .and_then(|walks| read_usb(fd, device, walks));
    finish(dir, read)
}

/// Why the USB mode opened no stick, from what Java saw: @devices Bulk-Only mass-storage devices
/// attached, the user's answer @granted to the permission dialog for the one there is; with one
/// and @granted, `UsbManager.openDevice` failed. Written and logged as [`run_smoke`]'s outcome.
fn usb_not_opened(dir: &Path, devices: jint, granted: bool) -> String {
    let why = match (devices, granted) {
        (1, false) => "the user did not allow access to the USB device".to_string(),
        (1, true) => "UsbManager.openDevice failed".to_string(),
        (n, _) => format!(
            "{n} USB mass-storage devices (class 8, subclass 6, protocol 0x50) attached, \
             exactly one needed"
        ),
    };
    finish(dir, Err(format!("usb: {why}")))
}

/// The outcome of a read in @dir: the manifest to [`RESULT`] or the error to [`ERROR`], logged;
/// returns the text for the screen.
fn finish(dir: &Path, read: Result<Vec<u8>>) -> String {
    let (name, bytes) = match read {
        Ok(manifest) => (RESULT, manifest),
        Err(e) => (ERROR, format!("{e}\n").into_bytes()),
    };
    let text = String::from_utf8_lossy(&bytes);
    for line in text.lines().filter(|l| !l.is_empty()) {
        log(Priority::Info, &format!("{name}: {line}"));
    }
    if let Err(e) = write_whole(dir, name, &bytes) {
        log(Priority::Error, &e);
        return e;
    }
    log(
        Priority::Info,
        &format!("done: {name}, {} bytes", bytes.len()),
    );
    format!("{name}\n\n{text}")
}

/// The manifest of [`IMAGE`] in @dir, or the error's text for [`ERROR`]. The block source is made
/// here, on the calling thread, while @image is open; the engine thread gets the source, never the
/// descriptor's number.
fn read_image_in(dir: &Path) -> Result<Vec<u8>> {
    let image = File::open(dir.join(IMAGE)).map_err(|e| format!("opening {IMAGE}: {e}"))?;
    image_source(image.as_raw_fd())
        .and_then(|(source, identity)| read_tree(source, Some(identity), 1))
        .map_err(|e| format!("engine: {e}"))
}

/// The manifest of the stick open on @fd, named `usb:`@device, read @walks times; or the error.
/// The source is made here, on the calling thread, while @fd is open: `Usbfs` holds a duplicate
/// of it. Its descriptor is open for writing, as usbfs needs, so no descriptor is checked
/// read-only: the USB source's guard is its command allow-list (block-source.md, *Read-only*).
fn read_usb(fd: BorrowedFd<'_>, device: &str, walks: u32) -> Result<Vec<u8>> {
    let name = format!("usb:{device}");
    let started = Instant::now();
    let transport = Usbfs::open(fd, &name).map_err(|e| format!("{name}: {e}"))?;
    let disk = UsbDisk::open(transport, &name).map_err(|e| format!("{name}: {e}"))?;
    let source = Aligned::new(disk).map_err(|e| format!("{name}: {e}"))?;
    log(
        Priority::Info,
        &format!("{name}: open in {} ms", started.elapsed().as_millis()),
    );
    let source = NamedSource {
        name: CString::new(name).map_err(|_| "the USB device's name has a NUL".to_string())?,
        source: Arc::new(source),
    };
    read_tree(source, None, walks).map_err(|e| format!("engine: {e}"))
}

/// @bytes into @dir/@name, written whole to `@name.tmp` and then renamed: the script never sees
/// half a result. The error is the text for the screen.
fn write_whole(dir: &Path, name: &str, bytes: &[u8]) -> Result<()> {
    let tmp: PathBuf = dir.join(format!("{name}.tmp"));
    fs::write(&tmp, bytes).map_err(|e| format!("writing {}: {e}", tmp.display()))?;
    fs::rename(&tmp, dir.join(name))
        .map_err(|e| format!("renaming {} to {name}: {e}", tmp.display()))
}

/// The manifest of @source, read @walks times on the engine thread (tools/android-glue's
/// [`run`](abfs_android_glue::run)): a panic there poisons the engine and becomes the error.
fn read_tree(source: NamedSource, identity: Option<(u64, u64)>, walks: u32) -> Result<Vec<u8>> {
    abfs_android_glue::run(move || read_walks(&source, identity, walks))
        .map_err(|e| e.to_string())
        .and_then(|read| read)
}

/// The image open on @fd as a block source: the file behind @fd opened again read-only
/// (`FileSource::from_fd`, decision D7), with a descriptor of its own, named `fd:N` in errors; and
/// its identity. @fd stays the caller's: neither kept nor closed.
fn image_source(fd: RawFd) -> Result<(NamedSource, (u64, u64))> {
    let file = FileSource::from_fd(fd).map_err(|e| e.to_string())?;
    let identity = file.identity();
    let name = CString::new(format!("fd:{fd}")).expect("a formatted number has no NUL");
    Ok((
        NamedSource {
            name,
            source: Arc::new(file),
        },
        identity,
    ))
}

/// The manifest of @source (tools/smoke-walk's [`Manifest`]), walked @walks times, each walk from
/// opening the engine to closing it, logged with its time; every walk must read the same tree.
/// The first failure ends it, with the walk's number and time. Runs on the engine thread only.
fn read_walks(source: &NamedSource, identity: Option<(u64, u64)>, walks: u32) -> Result<Vec<u8>> {
    let name = source.name.to_string_lossy();
    let mut first: Option<Vec<u8>> = None;
    for walk in 1..=walks {
        let started = Instant::now();
        let mut counted = Counted::default();
        let read = abfs_smoke_walk::read_source(source, identity, None, &mut counted);
        let secs = started.elapsed().as_secs_f64();
        if let Err(e) = read {
            return Err(match walks {
                1 => e,
                _ => format!("walk {walk} of {walks}, failed after {secs:.3} s: {e}"),
            });
        }
        log(
            Priority::Info,
            &format!(
                "{name}: walk {walk} of {walks}: {} entries, {} bytes of file data in {secs:.3} s",
                counted.entries, counted.file_bytes
            ),
        );
        let manifest = counted.manifest.into_bytes();
        match &first {
            None => first = Some(manifest),
            Some(f) if *f != manifest => {
                return Err(format!(
                    "walk {walk} of {walks} read another tree than walk 1"
                ));
            }
            Some(_) => {}
        }
    }
    first.ok_or_else(|| "no walk asked".to_string())
}

/// A walk's [`Manifest`], with its entries and file bytes counted for the log.
#[derive(Default)]
struct Counted {
    manifest: Manifest,
    entries: u64,
    file_bytes: u64,
}

impl Visit for Counted {
    fn image_fd(&mut self, fd: &str, flags: u32) {
        self.manifest.image_fd(fd, flags);
    }

    fn entry(&mut self, rel: &Path, entry: Entry) -> Result<()> {
        self.entries += 1;
        if let Entry::File(data) = &entry {
            self.file_bytes += data.size();
        }
        self.manifest.entry(rel, entry)
    }
}

/// `SmokeActivity.runSmoke(filesDir: String): String`: the smoke test in @files_dir (see the
/// crate's documentation); the returned text is for the screen. Throws nothing of its own.
///
/// # Safety
/// Called by the JVM only: @env is the calling thread's JNIEnv, with no exception pending.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_org_androidbcachefs_smoke_SmokeActivity_runSmoke(
    env: *mut JNIEnv,
    _class: jclass,
    files_dir: jstring,
) -> jstring {
    abfs_android_glue::start(TAG);
    // SAFETY: as this function's.
    let shown = match unsafe { from_java(env, files_dir, FILES_DIR) } {
        Ok(dir) => {
            caught(|| run_smoke(Path::new(&dir))).unwrap_or_else(|e| log_error(e.to_string()))
        }
        Err(e) => log_error(e),
    };
    // SAFETY: as this function's.
    unsafe { to_java(env, &shown) }
}

/// `SmokeActivity.runUsbSmoke(filesDir: String, fd: int, device: String, walks: int): String`:
/// the USB mode in @files_dir (see the crate's documentation) on @fd, the open descriptor of a
/// `UsbDeviceConnection` that Java keeps and closes after the call, named by @device
/// (`UsbDevice.getDeviceName`); the returned text is for the screen. Throws nothing of its own.
///
/// # Safety
/// Called by the JVM only: @env is the calling thread's JNIEnv, with no exception pending; @fd is
/// open for the whole call.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_org_androidbcachefs_smoke_SmokeActivity_runUsbSmoke(
    env: *mut JNIEnv,
    _class: jclass,
    files_dir: jstring,
    fd: jint,
    device: jstring,
    walks: jint,
) -> jstring {
    abfs_android_glue::start(TAG);
    // SAFETY: as this function's.
    let args = unsafe { from_java(env, files_dir, FILES_DIR) }
        // SAFETY: as this function's.
        .and_then(|dir| Ok((dir, unsafe { from_java(env, device, "USB device name") }?)));
    let shown = match args {
        Ok(_) if fd < 0 => log_error(format!("usb: no descriptor ({fd})")),
        Ok((dir, device)) => {
            // SAFETY: @fd is open for the whole call (this function's contract); it is only
            // borrowed, never closed here.
            let fd = unsafe { BorrowedFd::borrow_raw(fd) };
            caught(AssertUnwindSafe(|| {
                run_usb_smoke(Path::new(&dir), fd, &device, walks)
            }))
            .unwrap_or_else(|e| log_error(e.to_string()))
        }
        Err(e) => log_error(e),
    };
    // SAFETY: as this function's.
    unsafe { to_java(env, &shown) }
}

/// `SmokeActivity.usbNotOpened(filesDir: String, devices: int, granted: boolean): String`: why the
/// USB mode opened no stick (see [`usb_not_opened`]), written to `result.error` in @files_dir; the
/// returned text is for the screen. Throws nothing of its own.
///
/// # Safety
/// Called by the JVM only: @env is the calling thread's JNIEnv, with no exception pending.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_org_androidbcachefs_smoke_SmokeActivity_usbNotOpened(
    env: *mut JNIEnv,
    _class: jclass,
    files_dir: jstring,
    devices: jint,
    granted: jboolean,
) -> jstring {
    abfs_android_glue::start(TAG);
    // SAFETY: as this function's.
    let shown = match unsafe { from_java(env, files_dir, FILES_DIR) } {
        Ok(dir) => caught(|| usb_not_opened(Path::new(&dir), devices, granted == JNI_TRUE))
            .unwrap_or_else(|e| log_error(e.to_string())),
        Err(e) => log_error(e),
    };
    // SAFETY: as this function's.
    unsafe { to_java(env, &shown) }
}

#[cfg(test)]
mod tests {
    use std::os::fd::AsFd;

    use super::*;

    /// A new, empty directory below the system's temporary directory, for one test.
    fn scratch(test: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("abfs-android-smoke-{test}-{}", std::process::id()));
        if dir.exists() {
            fs::remove_dir_all(&dir).expect("removing an old scratch directory");
        }
        fs::create_dir_all(&dir).expect("making a scratch directory");
        dir
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(dir)
            .expect("listing")
            .map(|e| {
                e.expect("an entry")
                    .file_name()
                    .into_string()
                    .expect("a UTF-8 name")
            })
            .collect();
        names.sort();
        names
    }

    #[test]
    fn missing_image_is_an_opening_error_in_result_error() {
        let dir = scratch("missing");
        let shown = run_smoke(&dir);
        let error = fs::read_to_string(dir.join(ERROR)).expect("result.error written");
        assert!(error.starts_with("opening smoke.img: "), "{error:?}");
        assert!(error.ends_with('\n'), "{error:?}");
        assert_eq!(shown, format!("{ERROR}\n\n{error}"));
        assert_eq!(names(&dir), [ERROR], "only the result, no .tmp");
        fs::remove_dir_all(&dir).expect("cleaning up");
    }

    #[test]
    fn usb_not_opened_says_why_in_result_error() {
        let dir = scratch("usb-not-opened");
        for (devices, granted, why) in [
            (0, false, "0 USB mass-storage devices"),
            (2, true, "2 USB mass-storage devices"),
            (1, false, "the user did not allow access"),
            (1, true, "UsbManager.openDevice failed"),
        ] {
            let shown = usb_not_opened(&dir, devices, granted);
            let error = fs::read_to_string(dir.join(ERROR)).expect("result.error written");
            assert!(error.starts_with(&format!("usb: {why}")), "{error:?}");
            assert_eq!(shown, format!("{ERROR}\n\n{error}"));
        }
        assert_eq!(names(&dir), [ERROR]);
        fs::remove_dir_all(&dir).expect("cleaning up");
    }

    #[test]
    fn usb_smoke_needs_a_walk() {
        let dir = scratch("usb-no-walk");
        let file = File::open(std::env::current_exe().expect("this test")).expect("opened");
        for walks in [0, -1] {
            run_usb_smoke(&dir, file.as_fd(), "/dev/bus/usb/001/002", walks);
            let error = fs::read_to_string(dir.join(ERROR)).expect("result.error written");
            assert_eq!(
                error,
                format!("usb: {walks} walks asked, at least 1 needed\n")
            );
        }
        fs::remove_dir_all(&dir).expect("cleaning up");
    }

    /// A descriptor that is no USB device's (an empty file: no descriptors in it) is an error in
    /// result.error that names the device, and the caller's descriptor stays open.
    #[test]
    fn usb_smoke_on_no_usb_device_is_an_error() {
        let dir = scratch("usb-not-usb");
        fs::write(dir.join("empty"), b"").expect("an empty file");
        let file = File::open(dir.join("empty")).expect("opened");
        let shown = run_usb_smoke(&dir, file.as_fd(), "/dev/bus/usb/001/002", 1);
        let error = fs::read_to_string(dir.join(ERROR)).expect("result.error written");
        assert!(error.starts_with("usb:/dev/bus/usb/001/002: "), "{error:?}");
        assert_eq!(shown, format!("{ERROR}\n\n{error}"));
        assert!(
            file.metadata().is_ok(),
            "the caller's descriptor is still open"
        );
        fs::remove_dir_all(&dir).expect("cleaning up");
    }

    #[test]
    fn write_whole_replaces_and_leaves_no_tmp() {
        let dir = scratch("replace");
        fs::write(dir.join(RESULT), b"old").expect("an old result");
        write_whole(&dir, RESULT, b"new\n").expect("written");
        assert_eq!(fs::read(dir.join(RESULT)).expect("read back"), b"new\n");
        assert_eq!(names(&dir), [RESULT]);
        fs::remove_dir_all(&dir).expect("cleaning up");
    }

    #[test]
    fn unwritable_directory_is_reported_on_screen() {
        let base = scratch("gone");
        let shown = run_smoke(&base.join("not-there"));
        assert!(
            shown.starts_with("writing ") && shown.contains("result.error.tmp: "),
            "{shown:?}"
        );
        fs::remove_dir_all(&base).expect("cleaning up");
    }

    /// The source a job carries reads the image after the caller's descriptor is closed and its
    /// number is open on another file (when the lowest free number comes back to it): it never
    /// goes back to the number.
    #[test]
    fn image_source_outlives_the_callers_descriptor() {
        use std::os::unix::fs::MetadataExt;
        fn sendable<T: Send + 'static>() {}
        sendable::<NamedSource>();

        let dir = scratch("owned");
        let bytes: Vec<u8> = (0..4096u32).map(|i| i as u8).collect();
        fs::write(dir.join(IMAGE), &bytes).expect("an image");
        fs::write(dir.join("other"), vec![0xffu8; 4096]).expect("another file");

        let image = File::open(dir.join(IMAGE)).expect("opening the image");
        let fd = image.as_raw_fd();
        let (source, identity) = image_source(fd).expect("a source");
        drop(image);
        let other = File::open(dir.join("other")).expect("opening the other file");

        assert_eq!(source.name.to_str(), Ok(format!("fd:{fd}").as_str()));
        let meta = fs::metadata(dir.join(IMAGE)).expect("the image's metadata");
        assert_eq!(identity, (meta.dev(), meta.ino()));
        let mut buf = vec![0u8; bytes.len()];
        source
            .source
            .read_at(0, &mut buf)
            .expect("reading the image");
        assert_eq!(buf, bytes);
        drop(other);
        fs::remove_dir_all(&dir).expect("cleaning up");
    }
}
