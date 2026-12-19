// SPDX-License-Identifier: GPL-2.0-only
//! The Android smoke test's native library (roadmap goal 3). One JNI call,
//! `org.androidbcachefs.smoke.SmokeActivity.runSmoke(filesDir)`: open `smoke.img` in the app's
//! files directory read-only, read it through the engine from a block source (tools/block-source's
//! `FileSource`; the walk of tools/smoke-walk, as tools/host-smoke), write the tree's manifest (the
//! format of scripts/tree-manifest.py) to `result.manifest` or the error to `result.error`, log
//! both to logcat under `abfs-smoke`, and return the text for the screen. scripts/android-smoke.sh
//! reads those files and lines; nothing is judged here. Every failure becomes text; no exception is
//! thrown and nothing unwinds into the JVM. The first panic poisons the engine: that call and every
//! later one fail without running it again (docs/contracts/jni-boundary.md, *Errors*).

use std::any::Any;
use std::ffi::{CStr, CString};
use std::fs::{self, File};
use std::os::fd::{AsRawFd, RawFd};
use std::panic::{self, AssertUnwindSafe, UnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock, mpsc};
use std::thread;
use std::time::Duration;

use abfs_block_source::FileSource;
use abfs_smoke_walk::{Manifest, NamedSource, Result};
use jni_sys::{JNIEnv, jclass, jsize, jstring};

/// The logcat tag scripts/android-smoke.sh filters on.
const TAG: &CStr = c"abfs-smoke";
/// In the app's files directory: the image scripts/android-smoke.sh puts there, and the two
/// results it waits for.
const IMAGE: &str = "smoke.img";
const RESULT: &str = "result.manifest";
const ERROR: &str = "result.error";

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

/// The smoke test in @dir: read [`IMAGE`], write the outcome, log it; returns the text for the
/// screen.
fn run_smoke(dir: &Path) -> String {
    let (name, bytes) = match read_image_in(dir) {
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
        .and_then(|(source, identity)| read_tree(source, identity))
        .map_err(|e| format!("engine: {e}"))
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
    /// The image's device and inode ([`FileSource::identity`]).
    identity: (u64, u64),
    /// Where the manifest, or the error, goes.
    reply: mpsc::SyncSender<Result<Vec<u8>>>,
}

/// The manifest of @source, read on the engine thread: one thread of this library's that never
/// exits, because the engine's set-up registers its thread with RCU for good and a JVM thread may
/// exit (docs/pitfalls.md).
fn read_tree(source: NamedSource, identity: (u64, u64)) -> Result<Vec<u8>> {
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
        reply,
    } in jobs
    {
        let name = source.name.to_string_lossy().into_owned();
        // A panic poisons the engine, and the source is dropped without another read: it may be
        // left in any state.
        let result = unpoisoned(AssertUnwindSafe(|| read_image(&source, identity)));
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

/// The manifest of @source (tools/smoke-walk's [`Manifest`]). Runs on the engine thread only.
fn read_image(source: &NamedSource, identity: (u64, u64)) -> Result<Vec<u8>> {
    let mut manifest = Manifest::default();
    abfs_smoke_walk::read_source(source, identity, None, &mut manifest)?;
    Ok(manifest.into_bytes())
}

fn panic_message(payload: &(dyn Any + Send)) -> &str {
    payload
        .downcast_ref::<&str>()
        .copied()
        .or_else(|| payload.downcast_ref::<String>().map(String::as_str))
        .unwrap_or("(no message)")
}

/// The Java string @s, or an error if it is null or not valid UTF-16.
///
/// # Safety
/// @env is the JNIEnv of the calling thread, with no exception pending; @s is null or a string.
unsafe fn from_java(env: *mut JNIEnv, s: jstring) -> Result<String> {
    if s.is_null() {
        return Err("no files directory (null)".to_string());
    }
    // SAFETY: @env points to the JVM's function table; Android's has every JNI 1.6 function.
    let jni = unsafe { (**env).v1_2 };
    // SAFETY: a valid env and string.
    let len = unsafe { (jni.GetStringLength)(env, s) };
    let mut units =
        vec![0u16; usize::try_from(len).map_err(|_| "a negative string length".to_string())?];
    // SAFETY: @units has room for the string's @len UTF-16 units.
    unsafe { (jni.GetStringRegion)(env, s, 0, len, units.as_mut_ptr()) };
    String::from_utf16(&units).map_err(|e| format!("the files directory is not valid UTF-16: {e}"))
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
    // SAFETY: as this function's.
    let shown = match unsafe { from_java(env, files_dir) } {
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

#[cfg(test)]
mod tests {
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
