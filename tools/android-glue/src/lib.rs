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
use std::cell::Cell;
use std::ffi::CStr;
use std::fmt;
use std::panic::{self, AssertUnwindSafe, UnwindSafe};
use std::sync::{Once, OnceLock, mpsc};
use std::thread;
use std::time::Duration;

pub mod jni;
mod kept;
mod log;
mod system;

pub use kept::{Kept, LINE_MAX, Line, ROOM_MAX, Source, breaks_a_line, kept, now, one_line, utc};
pub use log::{Priority, log, log_apart, log_error, log_stderr, start, to_logcat};
pub use system::property;

/// How long a caller waits for the engine thread's answer: far longer than a read of the smoke
/// image takes, so only a hung engine reaches it. Longer than scripts/android-smoke.sh's
/// `TIMEOUT_S` on purpose: this guards the app against a hung engine, that is the test's own budget.
pub const REPLY_TIMEOUT: Duration = Duration::from_secs(600);

/// Whether logcat may have the names of files: in debug builds only, the debug APK's among them.
pub const NAMES_LOGGED: bool = cfg!(any(debug_assertions, feature = "names-logged"));

/// A panic that was caught.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Panic {
    /// Its text. It can hold what the engine read from a disk.
    pub message: String,
    /// Where in the code, as the end of the file's path and the line, if known.
    pub place: Option<String>,
}

impl Panic {
    /// That there was one and where, without its text.
    pub fn unnamed(&self) -> String {
        match &self.place {
            Some(place) => format!("panic at {place}"),
            None => "panic".to_string(),
        }
    }
}

impl fmt::Display for Panic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "panic: {}", self.message)
    }
}

/// Why a job gave no answer of its own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// This call panicked. The engine is poisoned from now on.
    Panicked(Panic),
    /// An earlier call panicked; nothing runs any more.
    Poisoned(Panic),
    /// The engine thread could not be started, or is gone.
    NoEngine(String),
    /// No answer within [`REPLY_TIMEOUT`]; the job may still be running.
    Timeout,
}

impl Failure {
    /// The text without that of a panic, for a report.
    pub fn unnamed(&self) -> String {
        self.text(Panic::unnamed)
    }

    /// The text, with that of a panic as @of has it.
    fn text(&self, of: impl Fn(&Panic) -> String) -> String {
        match self {
            Failure::Panicked(panic) => format!(
                "internal error: {}; the engine is poisoned, every later call fails",
                of(panic)
            ),
            Failure::Poisoned(first) => format!(
                "the engine is poisoned by an earlier panic ({}); restart the app",
                of(first)
            ),
            Failure::NoEngine(why) => why.clone(),
            Failure::Timeout => format!(
                "no answer from the engine thread within {} s",
                REPLY_TIMEOUT.as_secs()
            ),
        }
    }
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text(Panic::to_string))
    }
}

impl std::error::Error for Failure {}

/// The first caught panic. Once set, the engine's state is unknown, so it is not run again.
static POISONED: OnceLock<Panic> = OnceLock::new();

/// The first panic, if the engine is poisoned.
pub fn poisoned() -> Option<&'static Panic> {
    POISONED.get()
}

thread_local! {
    /// Where this thread panicked last; what a panic is caught with does not say it.
    static PLACE: Cell<Option<String>> = const { Cell::new(None) };
    /// Whether a panic of this thread will be caught and its text must not get to logcat.
    static HUSHED: Cell<bool> = const { Cell::new(false) };
}

/// The panics of this process leave their place in [`PLACE`]. What was done about them before is still
/// done, which prints their text to stderr, except for a [`HUSHED`] one: of that logcat gets the place.
fn note_places() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let before = panic::take_hook();
        panic::set_hook(Box::new(move |info| {
            let at = info.location().map(|l| place(l.file(), l.line()));
            if HUSHED.try_with(Cell::get).unwrap_or(false) {
                let at = at.as_deref().unwrap_or("a place not known");
                log::to_logcat(Priority::Error, &format!("panicked at {at}"));
            } else {
                before(info);
            }
            // A thread that is ending has no PLACE any more, and nobody who would ask for it.
            let _ = PLACE.try_with(|p| p.set(at));
        }));
    });
}

/// The line @line of @file, of whose path only the end is told: the rest is of the computer it was built on.
fn place(file: &str, line: u32) -> String {
    const PARTS: usize = 3;
    let parts: Vec<&str> = file.split('/').collect();
    let end = parts[parts.len().saturating_sub(PARTS)..].join("/");
    format!("{end}:{line}")
}

/// @f on the calling thread, with a panic in it caught: it poisons the engine and becomes
/// [`Failure::Panicked`].
pub fn caught<T>(f: impl FnOnce() -> T + UnwindSafe) -> Result<T, Failure> {
    caught_apart(f).map_err(|panic| {
        POISONED.get_or_init(|| panic.clone());
        Failure::Panicked(panic)
    })
}

/// As [`caught`], but the engine goes on: for code that has no part in the engine's state, which is
/// the drawing of the screens (jni-boundary.md, *Errors*).
pub fn caught_apart<T>(f: impl FnOnce() -> T + UnwindSafe) -> Result<T, Panic> {
    catch(NAMES_LOGGED, f)
}

/// @f with a panic in it caught. Its text goes to stderr, so to logcat, if that may have the @names of
/// files; else only to the log kept in memory, among the engine's lines, for the full report.
fn catch<T>(names: bool, f: impl FnOnce() -> T + UnwindSafe) -> Result<T, Panic> {
    note_places();
    let outer = HUSHED.replace(!names);
    let done = panic::catch_unwind(f);
    HUSHED.set(outer);
    done.map_err(|p| {
        let panic = Panic {
            message: panic_message(&*p).to_string(),
            place: PLACE.take(),
        };
        if !names {
            // Not in the hook: the thread may have panicked with the log's lock.
            let whole = format!("{}:\n{}", panic.unnamed(), panic.message);
            for line in whole.lines().filter(|line| !line.is_empty()) {
                kept::keep(Source::Engine, Priority::Error, line);
            }
        }
        panic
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
    fn a_panic_caught_apart_does_not_stop_the_engine() {
        let panic = caught_apart(|| panic!("in the drawing")).expect_err("a panic");
        assert_eq!(panic.message, "in the drawing");
        let place = panic.place.as_deref().expect("where it was");
        assert!(place.starts_with("android-glue/src/lib.rs:"), "{place}");
        assert_eq!(poisoned(), None);
        assert_eq!(run(|| 1), Ok(1));
        assert_eq!(caught_apart(|| 2), Ok(2));
    }

    /// Runs itself in a process of its own, as it is about all that gets to stderr.
    #[test]
    fn a_hushed_panic_prints_its_place_and_keeps_its_text() {
        const CHILD: &str = "ABFS_TEST_HUSHED";
        if std::env::var_os(CHILD).is_some() {
            let hushed = catch(false, || {
                // Within it one that is not: afterwards it is hushed again.
                catch(true, || panic!("told: inner")).expect_err("a panic");
                panic!("secret.txt\n\nand more")
            });
            let hushed = hushed.expect_err("a panic");
            assert_eq!(hushed.message, "secret.txt\n\nand more");
            let kept = kept();
            let texts: Vec<&str> = kept.of(Source::Engine).map(|l| &*l.text).collect();
            let place = format!("{}:", hushed.unnamed());
            assert_eq!(texts, [&*place, "secret.txt", "and more"]);
            catch(true, || panic!("told: may have names")).expect_err("a panic");
            let uncaught = thread::spawn(|| panic!("told: nobody catches it"));
            uncaught.join().expect_err("a panic");
            return;
        }
        let name = "tests::a_hushed_panic_prints_its_place_and_keeps_its_text";
        let child = std::process::Command::new(std::env::current_exe().expect("this test"))
            .args(["--exact", name, "--nocapture"])
            .env(CHILD, "1")
            .output()
            .expect("a child");
        let stderr = String::from_utf8_lossy(&child.stderr);
        assert!(child.status.success(), "{stderr}");
        for told in ["inner", "may have names", "nobody catches it"] {
            assert!(stderr.contains(&format!("told: {told}")), "{stderr}");
        }
        assert!(
            stderr.contains(": panicked at android-glue/src/lib.rs:"),
            "{stderr}"
        );
        for hushed in ["secret.txt", "and more"] {
            assert!(!stderr.contains(hushed), "{stderr}");
        }
    }

    #[test]
    fn failures_say_what_happened() {
        let boom = |place: Option<&str>| Panic {
            message: "boom".into(),
            place: place.map(String::from),
        };
        let panicked = Failure::Panicked(boom(None)).to_string();
        assert!(
            panicked.starts_with("internal error: panic: boom; "),
            "{panicked}"
        );
        assert!(panicked.contains("poisoned"), "{panicked}");
        let poisoned = Failure::Poisoned(boom(None)).to_string();
        assert!(
            poisoned.contains("earlier panic (panic: boom)"),
            "{poisoned}"
        );
        assert!(Failure::Timeout.to_string().contains("600 s"));
        // Without the text of the panic: where it was, or only that there was one.
        let at = Failure::Panicked(boom(Some("src/a.rs:7"))).unnamed();
        assert!(
            at.starts_with("internal error: panic at src/a.rs:7; "),
            "{at}"
        );
        let at = Failure::Poisoned(boom(None)).unnamed();
        assert!(at.contains("earlier panic (panic); "), "{at}");
        let gone = Failure::NoEngine("gone".into());
        assert_eq!(
            (gone.unnamed(), gone.to_string()),
            ("gone".into(), "gone".into())
        );
    }

    #[test]
    fn a_place_is_the_end_of_its_path() {
        assert_eq!(
            place("/home/name/fs/btree/iter.rs", 6),
            "fs/btree/iter.rs:6"
        );
        assert_eq!(place("lib.rs", 1), "lib.rs:1");
    }
}
