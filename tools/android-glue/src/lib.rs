// SPDX-License-Identifier: GPL-2.0-only
//! What the Android libraries share (plan-goal5 S7): the smoke test's (`tools/android-smoke/rust`)
//! and the app's (`tools/app/rust`). [`run`] hands a job to the one engine thread, which never
//! exits (docs/contracts/jni-boundary.md, *Threading*; docs/gaps.md G18); a panic in a job, or
//! in [`caught`] on the calling thread, poisons the engine: that call and every later one fail
//! without running it again (jni-boundary.md, *Errors*). [`log`] writes to logcat, and
//! [`start`] sends the process's stderr there too (G22); the newest of these lines are also [`kept()`] in
//! memory. [`jni`] holds the string and exception
//! helpers of the hand-written JNI calls.

use std::any::Any;
use std::ffi::CStr;
use std::fmt;
use std::panic::{self, AssertUnwindSafe, UnwindSafe};
use std::sync::{OnceLock, mpsc};
use std::thread;
use std::time::Duration;

pub mod jni;
mod kept;
mod log;
mod system;

pub use kept::{
    BYTES_MAX, Kept, LINE_MAX, LINES_MAX, Line, breaks_a_line, kept, now, one_line, utc,
};
pub use log::{Priority, log, log_apart, log_error, start};
pub use system::property;

/// How long a caller waits for the engine thread's answer: far longer than a read of the smoke
/// image takes, so only a hung engine reaches it. Longer than scripts/android-smoke.sh's
/// `TIMEOUT_S` on purpose: this guards the app against a hung engine, that is the test's own budget.
pub const REPLY_TIMEOUT: Duration = Duration::from_secs(600);

/// Why a job gave no answer of its own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// This call panicked; the message is the panic's. The engine is poisoned from now on.
    Panicked(String),
    /// An earlier call panicked (its message); nothing runs any more.
    Poisoned(String),
    /// The engine thread could not be started, or is gone.
    NoEngine(String),
    /// No answer within [`REPLY_TIMEOUT`]; the job may still be running.
    Timeout,
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Failure::Panicked(msg) => write!(
                f,
                "internal error: {msg}; the engine is poisoned, every later call fails"
            ),
            Failure::Poisoned(first) => write!(
                f,
                "the engine is poisoned by an earlier panic ({first}); restart the app"
            ),
            Failure::NoEngine(why) => f.write_str(why),
            Failure::Timeout => write!(
                f,
                "no answer from the engine thread within {} s",
                REPLY_TIMEOUT.as_secs()
            ),
        }
    }
}

impl std::error::Error for Failure {}

/// The first caught panic's message. Once set, the engine's state is unknown, so it is not run again.
static POISONED: OnceLock<String> = OnceLock::new();

/// The first panic's message, if the engine is poisoned.
pub fn poisoned() -> Option<&'static str> {
    POISONED.get().map(String::as_str)
}

/// @f on the calling thread, with a panic in it caught: it poisons the engine and becomes
/// [`Failure::Panicked`].
pub fn caught<T>(f: impl FnOnce() -> T + UnwindSafe) -> Result<T, Failure> {
    panic::catch_unwind(f).map_err(|p| {
        let msg = format!("panic: {}", panic_message(&*p));
        POISONED.get_or_init(|| msg.clone());
        Failure::Panicked(msg)
    })
}

/// @f, unless the engine is poisoned; see [`caught`].
fn unpoisoned<T>(f: impl FnOnce() -> T + UnwindSafe) -> Result<T, Failure> {
    match POISONED.get() {
        Some(first) => Err(Failure::Poisoned(first.clone())),
        None => caught(f),
    }
}

fn panic_message(payload: &(dyn Any + Send)) -> &str {
    payload
        .downcast_ref::<&str>()
        .copied()
        .or_else(|| payload.downcast_ref::<String>().map(String::as_str))
        .unwrap_or("(no message)")
}

/// A job for the engine thread: it sends its own answer.
type Job = Box<dyn FnOnce() + Send>;

/// @job's answer, run on the engine thread: one thread of this library's that never exits,
/// because the engine's set-up registers its thread with RCU for good and a JVM thread may exit
/// (docs/pitfalls.md). Jobs run one at a time, in order. A panic in @job poisons the engine
/// (see [`caught`]); a poisoned engine runs no job.
pub fn run<T: Send + 'static>(job: impl FnOnce() -> T + Send + 'static) -> Result<T, Failure> {
    static ENGINE: OnceLock<Result<mpsc::Sender<Job>, String>> = OnceLock::new();
    let engine = ENGINE.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<Job>();
        thread::Builder::new()
            .name("abfs-engine".into())
            .spawn(move || engine_thread(rx))
            .map(|_| tx)
            .map_err(|e| format!("starting the engine thread: {e}"))
    });
    let engine = engine.as_ref().map_err(|e| Failure::NoEngine(e.clone()))?;
    let gone = || Failure::NoEngine("the engine thread is gone".to_string());
    let (reply, reply_rx) = mpsc::sync_channel(1);
    let job: Job = Box::new(move || {
        // A panic poisons the engine, and what the job holds is dropped without another use.
        let answer = unpoisoned(AssertUnwindSafe(job));
        if reply.send(answer).is_err() {
            log(
                Priority::Error,
                &format!(
                    "a job answered after its caller stopped waiting ({} s); the answer is dropped",
                    REPLY_TIMEOUT.as_secs()
                ),
            );
        }
    });
    engine.send(job).map_err(|_| gone())?;
    match reply_rx.recv_timeout(REPLY_TIMEOUT) {
        Ok(answer) => answer,
        Err(mpsc::RecvTimeoutError::Timeout) => Err(Failure::Timeout),
        Err(mpsc::RecvTimeoutError::Disconnected) => Err(gone()),
    }
}

/// The engine thread: set the engine up once, then run jobs until the process ends.
fn engine_thread(jobs: mpsc::Receiver<Job>) {
    abfs_fs_read::init();
    for job in jobs {
        job();
    }
}

/// The name logcat shows for this library, set by [`start`]; `abfs` before.
fn tag() -> &'static CStr {
    log::TAG.get().copied().unwrap_or(c"abfs")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn run_answers_on_one_thread_that_is_not_the_callers() {
        let caller = thread::current().id();
        let first = run(|| thread::current().id()).expect("an answer");
        let second = run(|| thread::current().id()).expect("an answer");
        assert_ne!(first, caller);
        assert_eq!(first, second, "one engine thread");
        assert_eq!(
            run(|| thread::current().name().map(str::to_string)),
            Ok(Some("abfs-engine".to_string()))
        );
    }

    #[test]
    fn failures_say_what_happened() {
        let panicked = Failure::Panicked("panic: boom".into()).to_string();
        assert!(
            panicked.starts_with("internal error: panic: boom; "),
            "{panicked}"
        );
        assert!(panicked.contains("poisoned"), "{panicked}");
        let poisoned = Failure::Poisoned("panic: boom".into()).to_string();
        assert!(
            poisoned.contains("earlier panic (panic: boom)"),
            "{poisoned}"
        );
        assert!(Failure::Timeout.to_string().contains("600 s"));
    }
}
