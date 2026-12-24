// SPDX-License-Identifier: GPL-2.0-only
//! A forced panic poisons the engine (jni-boundary.md, *Errors*; docs/gaps.md G11): on the
//! engine thread and on the calling thread, the panicking call fails with the panic's message,
//! every later call fails naming the first panic without running its job, and the engine thread
//! is still there to say so. A test binary of its own: the poison lasts as long as the process.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use abfs_android_glue::{Failure, Priority, caught, kept, log, poisoned, run};

#[test]
fn a_panic_poisons_the_engine_for_every_later_call() {
    assert_eq!(run(|| 7), Ok(7), "a sound engine answers");
    assert_eq!(poisoned(), None);

    let first = run(|| -> u32 { panic!("forced on the engine thread") });
    assert_eq!(
        first,
        Err(Failure::Panicked(
            "panic: forced on the engine thread".into()
        ))
    );
    assert_eq!(poisoned(), Some("panic: forced on the engine thread"));

    let ran = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&ran);
    let later = run(move || flag.store(true, Ordering::SeqCst));
    assert_eq!(
        later,
        Err(Failure::Poisoned(
            "panic: forced on the engine thread".into()
        ))
    );
    assert!(!ran.load(Ordering::SeqCst), "a poisoned engine runs no job");
    assert!(
        later.unwrap_err().to_string().contains("restart the app"),
        "the message says what to do"
    );

    let on_caller = caught(|| -> u32 { panic!("forced on the calling thread") });
    assert_eq!(
        on_caller,
        Err(Failure::Panicked(
            "panic: forced on the calling thread".into()
        ))
    );
    assert_eq!(
        poisoned(),
        Some("panic: forced on the engine thread"),
        "the first panic stays the one named"
    );

    log(Priority::Error, "logged after the panic");
    let last = kept().lines().last().map(|l| l.text.to_string());
    assert_eq!(last.as_deref(), Some("logged after the panic"));
}
