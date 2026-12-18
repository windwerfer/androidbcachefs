// SPDX-License-Identifier: GPL-2.0-only
//! The Android smoke test's native library (roadmap goal 3). One JNI call,
//! `org.androidbcachefs.smoke.Engine.readTree(fd)`: read the bcachefs image open on descriptor `fd`
//! through the engine from a block source (tools/block-source's `FileSource`; the walk of
//! tools/smoke-walk, as tools/host-smoke) and return the tree's manifest, in the format of
//! scripts/tree-manifest.py. A failure, a panic included, is thrown as
//! an `EngineException` carrying its message; nothing unwinds into the JVM. The first panic poisons
//! the engine: that call and every later one fail without running it again
//! (docs/contracts/jni-boundary.md, *Errors*).

use std::any::Any;
use std::ffi::{CStr, CString};
use std::panic::{self, UnwindSafe};
use std::sync::{mpsc, Arc, OnceLock};
use std::thread;
use std::time::Duration;

use abfs_block_source::FileSource;
use abfs_smoke_walk::{Manifest, NamedSource, Result};
use jni_sys::{JNIEnv, jbyteArray, jclass, jint, jsize};

const EXCEPTION_CLASS: &CStr = c"org/androidbcachefs/smoke/EngineException";

/// How long a caller waits for the engine thread's answer: far longer than a read of the smoke
/// image takes, so only a hung engine reaches it.
const REPLY_TIMEOUT: Duration = Duration::from_secs(600);

/// The first caught panic's message. Once set, the engine's state is unknown, so it is not run again.
static POISONED: OnceLock<String> = OnceLock::new();

/// @f, unless the engine is poisoned; a panic in it poisons the engine and becomes the call's error.
fn unpoisoned<T>(f: impl FnOnce() -> Result<T> + UnwindSafe) -> Result<T> {
    if let Some(first) = POISONED.get() {
        return Err(format!("the engine is poisoned by an earlier panic ({first}); restart the app"));
    }
    panic::catch_unwind(f).unwrap_or_else(|p| {
        let msg = format!("panic: {}", panic_message(&*p));
        POISONED.get_or_init(|| msg.clone());
        Err(format!("internal error: {msg}; the engine is poisoned, every later call fails"))
    })
}

/// A request to the engine thread: the descriptor, and where the manifest goes.
type Job = (jint, mpsc::SyncSender<Result<Vec<u8>>>);

/// The manifest of the image open on @fd, read on the engine thread: one thread of this library's
/// that never exits, because the engine's set-up registers its thread with RCU for good and a JVM
/// thread may exit (docs/pitfalls.md).
fn read_tree(fd: jint) -> Result<Vec<u8>> {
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
    let (reply_tx, reply_rx) = mpsc::sync_channel(1);
    engine.send((fd, reply_tx))
        .map_err(|_| "the engine thread is gone".to_string())?;
    match reply_rx.recv_timeout(REPLY_TIMEOUT) {
        Ok(result) => result,
        Err(mpsc::RecvTimeoutError::Timeout) => {
            Err(format!("no answer from the engine thread within {} s", REPLY_TIMEOUT.as_secs()))
        }
        Err(mpsc::RecvTimeoutError::Disconnected) => Err("the engine thread is gone".to_string()),
    }
}

/// The engine thread: set the engine up once, then serve requests until the process ends. A panic
/// in one request becomes that request's error and poisons the engine; the thread goes on, and
/// answers every later request with the poisoning.
fn engine_thread(jobs: mpsc::Receiver<Job>) {
    abfs_smoke_walk::init();
    for (fd, reply) in jobs {
        let result = unpoisoned(|| read_image(fd));
        if reply.send(result).is_err() {
            // The caller stopped waiting (REPLY_TIMEOUT): there is nobody to tell.
        }
    }
}

/// The manifest of the image open on @fd (tools/smoke-walk's [`Manifest`]), read through a block
/// source: the file behind @fd opened again read-only (`FileSource::from_fd`, decision D7), named
/// `fd:N` in errors. @fd stays the caller's: neither kept nor closed. Runs on the engine thread only.
fn read_image(fd: jint) -> Result<Vec<u8>> {
    let file = FileSource::from_fd(fd).map_err(|e| e.to_string())?;
    let identity = file.identity();
    let name = CString::new(format!("fd:{fd}")).map_err(|_| "a source name has a NUL".to_string())?;
    let mut manifest = Manifest::default();
    abfs_smoke_walk::read_source(&NamedSource { name, source: Arc::new(file) }, identity, None, &mut manifest)?;
    Ok(manifest.into_bytes())
}

fn panic_message(payload: &(dyn Any + Send)) -> &str {
    payload.downcast_ref::<&str>().copied()
        .or_else(|| payload.downcast_ref::<String>().map(String::as_str))
        .unwrap_or("(no message)")
}

/// A new Java byte array holding @bytes; null with the JVM's exception pending if it has no
/// memory for it.
///
/// # Safety
/// @env is the JNIEnv of the calling thread, with no exception pending.
unsafe fn new_byte_array(env: *mut JNIEnv, bytes: &[u8]) -> jbyteArray {
    let Ok(len) = jsize::try_from(bytes.len()) else {
        // SAFETY: as this function's.
        unsafe { throw(env, &format!("a result of {} bytes is too large for a Java array", bytes.len())) };
        return std::ptr::null_mut();
    };
    // SAFETY: @env points to the JVM's function table, which has every JNI 1.1 function.
    let jni = unsafe { (**env).v1_1 };
    // SAFETY: a valid env and length.
    let array = unsafe { (jni.NewByteArray)(env, len) };
    if !array.is_null() {
        // SAFETY: @array has @len elements, and @bytes is @len bytes long.
        unsafe { (jni.SetByteArrayRegion)(env, array, 0, len, bytes.as_ptr().cast()) };
    }
    array
}

/// Throws an `EngineException` with @msg (a NUL in it becomes `?`).
///
/// # Safety
/// As [`new_byte_array`].
unsafe fn throw(env: *mut JNIEnv, msg: &str) {
    let msg: Vec<u8> = msg.bytes().map(|b| if b == 0 { b'?' } else { b }).chain([0]).collect();
    // SAFETY: @env points to the JVM's function table, which has every JNI 1.1 function.
    let jni = unsafe { (**env).v1_1 };
    // SAFETY: a valid env and a NUL-terminated class name. If the class is missing, FindClass
    // leaves NoClassDefFoundError pending, which is thrown instead.
    let class = unsafe { (jni.FindClass)(env, EXCEPTION_CLASS.as_ptr()) };
    if !class.is_null() {
        // SAFETY: a class with a (String) constructor and a NUL-terminated message.
        unsafe { (jni.ThrowNew)(env, class, msg.as_ptr().cast()) };
    }
}

/// `Engine.readTree(fd: Int): ByteArray`. @fd stays the caller's: it is neither kept nor closed.
///
/// # Safety
/// Called by the JVM only: @env is the calling thread's JNIEnv, with no exception pending.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_org_androidbcachefs_smoke_Engine_readTree(
    env: *mut JNIEnv,
    _class: jclass,
    fd: jint,
) -> jbyteArray {
    match unpoisoned(|| read_tree(fd)) {
        // SAFETY: as this function's.
        Ok(bytes) => unsafe { new_byte_array(env, &bytes) },
        Err(e) => {
            // SAFETY: as above.
            unsafe { throw(env, &e) };
            std::ptr::null_mut()
        }
    }
}
