// SPDX-License-Identifier: GPL-2.0-only
//! Several threads log while another copies the log (plan-goal6 S3): each copy is within its bounds
//! and has every thread's lines whole, in order and without a gap, and at the end each line is there
//! or counted as dropped. A test binary of its own, as the log is the process's.

use std::thread;

use abfs_android_glue::{Kept, Priority, ROOM_MAX, Source, kept, log};

const THREADS: usize = 4;
const EACH: usize = 1500;

fn check(copy: &Kept) {
    let bytes: usize = copy.lines().map(|l| l.to_string().len() + 1).sum();
    assert!(bytes <= ROOM_MAX, "{bytes}");
    let mut last = [None; THREADS];
    for line in copy.lines() {
        let (thread, n) = line.text.split_once(' ').expect("a whole line");
        let thread: usize = thread.parse().expect("a thread");
        let n: usize = n.parse().expect("a number");
        if let Some(last) = last[thread] {
            assert_eq!(n, last + 1, "thread {thread}");
        }
        last[thread] = Some(n);
    }
}

#[test]
fn threads_log_while_the_log_is_copied() {
    let writers: Vec<_> = (0..THREADS)
        .map(|t| {
            thread::spawn(move || (0..EACH).for_each(|n| log(Priority::Info, &format!("{t} {n}"))))
        })
        .collect();
    while writers.iter().any(|w| !w.is_finished()) {
        check(&kept());
    }
    for writer in writers {
        writer.join().expect("a writer");
    }
    let end = kept();
    check(&end);
    assert!(end.dropped(Source::App) > 0, "more than there is room for");
    assert_eq!(end.written(Source::App), (THREADS * EACH) as u64);
}
