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
//! Every failure becomes text; no exception is thrown and nothing unwinds into the JVM. The first
//! panic poisons the engine: that call and every later one fail without running it again (docs/contracts/jni-boundary.md, *Errors*). On Android
//! the process's stderr, where the engine and the block source write what failed, goes to logcat
//! under the same tag (gap G22).

use std::any::Any;
use std::ffi::{CStr, CString};
use std::fs::{self, File};
#[cfg(any(test, target_os = "android"))]
use std::io::{self, Read};
use std::os::fd::{AsRawFd, BorrowedFd, RawFd};
use std::panic::{self, AssertUnwindSafe, UnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use abfs_block_source::FileSource;
use abfs_block_source::usb::disk::UsbDisk;
use abfs_block_source::usb::usbfs::Usbfs;
use abfs_smoke_walk::{Entry, Manifest, NamedSource, Result, Visit};
use bcachefs_kernel::os::block_source::Aligned;
use jni_sys::{JNI_TRUE, JNIEnv, jboolean, jclass, jint, jsize, jstring};

/// The logcat tag scripts/android-smoke.sh filters on.
const TAG: &CStr = c"abfs-smoke";
/// In the app's files directory: the image scripts/android-smoke.sh puts there, and the two
/// results it waits for.
const IMAGE: &str = "smoke.img";
const RESULT: &str = "result.manifest";
const ERROR: &str = "result.error";
/// The files directory, as [`from_java`] names it in errors.
const FILES_DIR: &str = "files directory";

/// How long a caller waits for the engine thread's answer: far longer than a read of the smoke
/// image takes, so only a hung engine reaches it. Longer than scripts/android-smoke.sh's
/// `TIMEOUT_S` on purpose: this guards the app against a hung engine, that is the test's own budget.
const REPLY_TIMEOUT: Duration = Duration::from_secs(600);

/// The first caught panic's message. Once set, the engine's state is unknown, so it is not run again.
static POISONED: OnceLock<String> = OnceLock::new();

/// @f, with a panic in it caught: it poisons the engine and becomes the call's error.
fn caught<T>(f: impl FnOnce() -> Result<T> + UnwindSafe) -> Result<T> {
    panic::catch_unwind(f).unwrap_or_else(|p| {
        let msg = format!("panic: {}", panic_message(&*p));
        POISONED.get_or_init(|| msg.clone());
        Err(format!(
            "internal error: {msg}; the engine is poisoned, every later call fails"
        ))
    })
}

/// @f, unless the engine is poisoned; see [`caught`].
fn unpoisoned<T>(f: impl FnOnce() -> Result<T> + UnwindSafe) -> Result<T> {
    if let Some(first) = POISONED.get() {
        return Err(format!(
            "the engine is poisoned by an earlier panic ({first}); restart the app"
        ));
    }
    caught(f)
}

/// Android's log priorities (`android/log.h`).
#[derive(Clone, Copy)]
enum Priority {
    Info = 4,
    #[cfg(target_os = "android")]
    Warn = 5,
    Error = 6,
}

#[cfg(target_os = "android")]
#[link(name = "log")]
unsafe extern "C" {
    fn __android_log_write(
        prio: std::ffi::c_int,
        tag: *const std::ffi::c_char,
        text: *const std::ffi::c_char,
    ) -> std::ffi::c_int;
}

/// @line to logcat under [`TAG`] (a NUL in it becomes `?`); to stderr off Android.
fn log(prio: Priority, line: &str) {
    #[cfg(target_os = "android")]
    {
        let text = CString::new(line.replace('\0', "?")).expect("NULs were replaced");
        // SAFETY: two NUL-terminated strings that outlive the call. The return value says only
        // whether logd took the line; there is nowhere else to report that.
        unsafe { __android_log_write(prio as std::ffi::c_int, TAG.as_ptr(), text.as_ptr()) };
    }
    #[cfg(not(target_os = "android"))]
    eprintln!("{} {}: {line}", TAG.to_string_lossy(), prio as i32);
}

#[cfg(any(test, target_os = "android"))]
/// The longest text sent to logcat as one entry, in bytes: logd keeps a little over 4000 bytes of
/// an entry (`LOGGER_ENTRY_MAX_PAYLOAD`, 4068, holds the tag and the text).
const LOG_TEXT_MAX: usize = 4000;
#[cfg(any(test, target_os = "android"))]
/// The longest UTF-8 encoding of one character, in bytes.
const UTF8_CHAR_MAX: usize = 4;

#[cfg(any(test, target_os = "android"))]
/// Every line of @input to @sink, until @input ends: without its `\n`, invalid UTF-8 replaced,
/// empty lines dropped, a line longer than [`LOG_TEXT_MAX`] in pieces (cut before a character
/// where one starts near the limit), and a last line without `\n` at the end. An error from
/// @input other than `Interrupted` ends it, after what was read is sent.
fn forward_lines(mut input: impl Read, mut sink: impl FnMut(&str)) -> io::Result<()> {
    let mut pending: Vec<u8> = Vec::with_capacity(2 * LOG_TEXT_MAX);
    let mut buf = [0u8; LOG_TEXT_MAX];
    loop {
        let n = match input.read(&mut buf) {
            Ok(0) => {
                send_line(&pending, &mut sink);
                return Ok(());
            }
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => {
                send_line(&pending, &mut sink);
                return Err(e);
            }
        };
        pending.extend_from_slice(&buf[..n]);
        loop {
            let newline = pending
                .iter()
                .take(LOG_TEXT_MAX + 1)
                .position(|&b| b == b'\n');
            let (end, next) = match newline {
                Some(i) => (i, i + 1),
                None if pending.len() > LOG_TEXT_MAX => {
                    let cut = piece_end(&pending);
                    (cut, cut)
                }
                None => break,
            };
            send_line(&pending[..end], &mut sink);
            pending.drain(..next);
        }
    }
}

#[cfg(any(test, target_os = "android"))]
/// Where the first piece of @line, longer than [`LOG_TEXT_MAX`], ends: before the character that
/// starts last within the limit, or at the limit if none starts near it.
fn piece_end(line: &[u8]) -> usize {
    let is_continuation = |b: u8| b & 0b1100_0000 == 0b1000_0000;
    (LOG_TEXT_MAX + 1 - UTF8_CHAR_MAX..=LOG_TEXT_MAX)
        .rev()
        .find(|&cut| !is_continuation(line[cut]))
        .unwrap_or(LOG_TEXT_MAX)
}

#[cfg(any(test, target_os = "android"))]
fn send_line(line: &[u8], sink: &mut impl FnMut(&str)) {
    if !line.is_empty() {
        sink(&String::from_utf8_lossy(line));
    }
}

/// This process's stderr to logcat from now on, once: a pipe on fd 2, read by a thread of its own
/// that logs each line (gap G22). The thread writes to logcat only, never to fd 2. If the set-up
/// fails, stderr stays as it was and one line says why.
#[cfg(target_os = "android")]
fn stderr_to_logcat() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        if let Err(e) = start_stderr_pump() {
            log(
                Priority::Error,
                &format!("stderr is not sent to logcat: {e}"),
            );
        }
    });
}

#[cfg(target_os = "android")]
fn start_stderr_pump() -> io::Result<()> {
    let (reader, writer) =
        io::pipe().map_err(|e| io::Error::new(e.kind(), format!("pipe: {e}")))?;
    let original = Arc::new(
        rustix::io::fcntl_dupfd_cloexec(io::stderr(), 0)
            .map_err(|e| io::Error::other(format!("duplicating stderr: {e}")))?,
    );
    rustix::stdio::dup2_stderr(&writer)
        .map_err(|e| io::Error::other(format!("pipe onto stderr: {e}")))?;
    let thread_original = Arc::clone(&original);
    thread::Builder::new()
        .name("abfs-stderr".into())
        .spawn(move || pump_stderr(reader, &thread_original))
        .map(drop)
        .map_err(|e| {
            let restored = match rustix::stdio::dup2_stderr(&*original) {
                Ok(()) => "stderr restored".to_string(),
                Err(r) => format!("restoring stderr failed: {r}"),
            };
            io::Error::new(e.kind(), format!("starting the thread: {e}; {restored}"))
        })
}

/// The pump's thread: @reader's lines to logcat. Should the pipe fail, the @original stderr comes
/// back on fd 2 before @reader is closed, so no writer is left blocked on a pipe nobody reads.
#[cfg(target_os = "android")]
fn pump_stderr(mut reader: io::PipeReader, original: &std::os::fd::OwnedFd) {
    let ended = forward_lines(&mut reader, |line| {
        log(Priority::Warn, &format!("stderr: {line}"))
    });
    let restored = rustix::stdio::dup2_stderr(original);
    let why = match &ended {
        Ok(()) => "its end".to_string(),
        Err(e) => format!("an error: {e}"),
    };
    let restored = match restored {
        Ok(()) => "stderr is back where it was".to_string(),
        Err(e) => format!("restoring stderr failed: {e}"),
    };
    log(
        Priority::Error,
        &format!("stderr is no longer sent to logcat (the pipe gave {why}); {restored}"),
    );
}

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

/// A request to the engine thread.
struct Job {
    /// The image: a source with a descriptor of its own, so the caller's may close at any time.
    source: NamedSource,
    /// The image file's device and inode ([`FileSource::identity`]); none for a USB device.
    identity: Option<(u64, u64)>,
    /// How many times it is walked; at least one.
    walks: u32,
    /// Where the manifest, or the error, goes.
    reply: mpsc::SyncSender<Result<Vec<u8>>>,
}

/// The manifest of @source, read @walks times on the engine thread: one thread of this library's
/// that never exits, because the engine's set-up registers its thread with RCU for good and a JVM
/// thread may exit (docs/pitfalls.md).
fn read_tree(source: NamedSource, identity: Option<(u64, u64)>, walks: u32) -> Result<Vec<u8>> {
    static ENGINE: OnceLock<std::result::Result<mpsc::Sender<Job>, String>> = OnceLock::new();
    let engine = ENGINE.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<Job>();
        thread::Builder::new()
            .name("abfs-engine".into())
            .spawn(move || engine_thread(rx))
            .map(|_| tx)
            .map_err(|e| format!("starting the engine thread: {e}"))
    });
    let engine = engine.as_ref().map_err(Clone::clone)?;
    let (reply, reply_rx) = mpsc::sync_channel(1);
    engine
        .send(Job {
            source,
            identity,
            walks,
            reply,
        })
        .map_err(|_| "the engine thread is gone".to_string())?;
    match reply_rx.recv_timeout(REPLY_TIMEOUT) {
        Ok(result) => result,
        Err(mpsc::RecvTimeoutError::Timeout) => Err(format!(
            "no answer from the engine thread within {} s",
            REPLY_TIMEOUT.as_secs()
        )),
        Err(mpsc::RecvTimeoutError::Disconnected) => Err("the engine thread is gone".to_string()),
    }
}

/// The engine thread: set the engine up once, then serve requests until the process ends. A panic
/// in one request becomes that request's error and poisons the engine; the thread goes on, and
/// answers every later request with the poisoning.
fn engine_thread(jobs: mpsc::Receiver<Job>) {
    abfs_smoke_walk::init();
    for Job {
        source,
        identity,
        walks,
        reply,
    } in jobs
    {
        let name = source.name.to_string_lossy().into_owned();
        // A panic poisons the engine, and the source is dropped without another read: it may be
        // left in any state.
        let result = unpoisoned(AssertUnwindSafe(|| read_walks(&source, identity, walks)));
        if let Err(mpsc::SendError(late)) = reply.send(result) {
            let outcome = match late {
                Ok(manifest) => format!("a manifest of {} bytes", manifest.len()),
                Err(e) => format!("the error: {e}"),
            };
            log(
                Priority::Error,
                &format!(
                    "{name}: answered after the caller stopped waiting ({} s), nobody took {outcome}",
                    REPLY_TIMEOUT.as_secs()
                ),
            );
        }
    }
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

fn panic_message(payload: &(dyn Any + Send)) -> &str {
    payload
        .downcast_ref::<&str>()
        .copied()
        .or_else(|| payload.downcast_ref::<String>().map(String::as_str))
        .unwrap_or("(no message)")
}

/// The Java string @s, @what in errors, or an error if it is null or not valid UTF-16.
///
/// # Safety
/// @env is the JNIEnv of the calling thread, with no exception pending; @s is null or a string.
unsafe fn from_java(env: *mut JNIEnv, s: jstring, what: &str) -> Result<String> {
    if s.is_null() {
        return Err(format!("no {what} (null)"));
    }
    // SAFETY: @env points to the JVM's function table; Android's has every JNI 1.6 function.
    let jni = unsafe { (**env).v1_2 };
    // SAFETY: a valid env and string.
    let len = unsafe { (jni.GetStringLength)(env, s) };
    let mut units =
        vec![0u16; usize::try_from(len).map_err(|_| "a negative string length".to_string())?];
    // SAFETY: @units has room for the string's @len UTF-16 units.
    unsafe { (jni.GetStringRegion)(env, s, 0, len, units.as_mut_ptr()) };
    String::from_utf16(&units).map_err(|e| format!("the {what} is not valid UTF-16: {e}"))
}

/// A new Java string holding @s; null with the JVM's exception pending if it has no memory for it.
///
/// # Safety
/// As [`from_java`].
unsafe fn to_java(env: *mut JNIEnv, s: &str) -> jstring {
    let units: Vec<u16> = s.encode_utf16().collect();
    let Ok(len) = jsize::try_from(units.len()) else {
        // SAFETY: as this function's.
        return unsafe {
            to_java(
                env,
                &format!(
                    "a result of {} UTF-16 units is too large for a Java string",
                    units.len()
                ),
            )
        };
    };
    // SAFETY: @env points to the JVM's function table, which has every JNI 1.1 function.
    let jni = unsafe { (**env).v1_1 };
    // SAFETY: a valid env, and @units holds @len UTF-16 units.
    unsafe { (jni.NewString)(env, units.as_ptr(), len) }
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
    #[cfg(target_os = "android")]
    stderr_to_logcat();
    // SAFETY: as this function's.
    let shown = match unsafe { from_java(env, files_dir, FILES_DIR) } {
        Ok(dir) => caught(|| Ok(run_smoke(Path::new(&dir)))).unwrap_or_else(|e| {
            log(Priority::Error, &e);
            e
        }),
        Err(e) => {
            log(Priority::Error, &e);
            e
        }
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
    #[cfg(target_os = "android")]
    stderr_to_logcat();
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
                Ok(run_usb_smoke(Path::new(&dir), fd, &device, walks))
            }))
            .unwrap_or_else(log_error)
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
    // SAFETY: as this function's.
    let shown = match unsafe { from_java(env, files_dir, FILES_DIR) } {
        Ok(dir) => caught(|| {
            Ok(usb_not_opened(
                Path::new(&dir),
                devices,
                granted == JNI_TRUE,
            ))
        })
        .unwrap_or_else(log_error),
        Err(e) => log_error(e),
    };
    // SAFETY: as this function's.
    unsafe { to_java(env, &shown) }
}

/// @e logged as an error; returned, for the screen.
fn log_error(e: String) -> String {
    log(Priority::Error, &e);
    e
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

    /// A reader that returns @0's items one per call, in order, then the end.
    struct Reads(std::collections::VecDeque<io::Result<Vec<u8>>>);

    impl Read for Reads {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            match self.0.pop_front() {
                None => Ok(0),
                Some(Err(e)) => Err(e),
                Some(Ok(bytes)) => {
                    assert!(bytes.len() <= buf.len(), "a test read fits the buffer");
                    buf[..bytes.len()].copy_from_slice(&bytes);
                    Ok(bytes.len())
                }
            }
        }
    }

    fn forwarded(reads: Vec<io::Result<Vec<u8>>>) -> (Vec<String>, io::Result<()>) {
        let mut lines = Vec::new();
        let ended = forward_lines(Reads(reads.into()), |l| lines.push(l.to_string()));
        (lines, ended)
    }

    #[test]
    fn forward_lines_joins_reads_drops_empty_lines_and_sends_the_last() {
        let (lines, ended) = forwarded(vec![
            Ok(b"read-only sou".to_vec()),
            Err(io::ErrorKind::Interrupted.into()),
            Ok(b"rce: fd:3\n\n\nsecond\nthi".to_vec()),
            Ok(b"rd, no newline".to_vec()),
        ]);
        assert!(ended.is_ok(), "{ended:?}");
        assert_eq!(
            lines,
            ["read-only source: fd:3", "second", "third, no newline"]
        );
    }

    #[test]
    fn forward_lines_replaces_invalid_utf8() {
        let (lines, ended) = forwarded(vec![Ok(b"bad \xff\xfe here\n\xc3".to_vec())]);
        assert!(ended.is_ok(), "{ended:?}");
        assert_eq!(lines, ["bad \u{fffd}\u{fffd} here", "\u{fffd}"]);
    }

    #[test]
    fn forward_lines_sends_what_it_has_and_the_error() {
        let (lines, ended) = forwarded(vec![
            Ok(b"one\npart".to_vec()),
            Err(io::Error::other("broken")),
            Ok(b"never read\n".to_vec()),
        ]);
        assert_eq!(lines, ["one", "part"]);
        assert_eq!(ended.expect_err("the error").to_string(), "broken");
    }

    #[test]
    fn forward_lines_cuts_long_lines_between_characters() {
        let line = format!("a{}", "\u{e9}".repeat(LOG_TEXT_MAX));
        let mut input = line.clone().into_bytes();
        input.extend_from_slice(b"\nshort\n");
        let reads = input.chunks(LOG_TEXT_MAX).map(|c| Ok(c.to_vec())).collect();
        let (lines, ended) = forwarded(reads);
        assert!(ended.is_ok(), "{ended:?}");
        assert_eq!(lines.last().map(String::as_str), Some("short"));
        let pieces = &lines[..lines.len() - 1];
        assert_eq!(
            pieces.len(),
            3,
            "{} bytes in pieces of at most {LOG_TEXT_MAX}",
            line.len()
        );
        assert!(
            pieces
                .iter()
                .all(|p| p.len() <= LOG_TEXT_MAX && !p.contains('\u{fffd}'))
        );
        assert_eq!(pieces.concat(), line);
    }

    #[test]
    fn forward_lines_keeps_a_line_of_exactly_the_limit_whole() {
        let line = "x".repeat(LOG_TEXT_MAX);
        let (lines, ended) = forwarded(vec![Ok(line.clone().into_bytes()), Ok(b"\n".to_vec())]);
        assert!(ended.is_ok(), "{ended:?}");
        assert_eq!(lines, [line]);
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
        sendable::<Job>();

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
