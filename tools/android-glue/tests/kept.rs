// SPDX-License-Identifier: GPL-2.0-only
//! Several threads log while another copies the log (plan-goal6 S3): each copy is within its bounds
//! and has every thread's lines whole, in order and without a gap, and at the end each line is there
//! or counted as dropped. A test binary of its own, as the log is the process's.

use std::thread;

use abfs_android_glue::{BYTES_MAX, Kept, LINES_MAX, Priority, kept, log};

const THREADS: usize = 4;
const EACH: usize = 1500;

fn check(copy: &Kept) {
    let bytes: usize = copy.lines().map(|l| l.text.len()).sum();
    assert!(copy.lines().len() <= LINES_MAX && bytes <= BYTES_MAX);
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
    assert_eq!(end.lines().len(), LINES_MAX);
    let dropped = usize::try_from(end.dropped()).expect("a small number");
    assert_eq!(end.lines().len() + dropped, THREADS * EACH);
}
