// SPDX-License-Identifier: GPL-2.0-only
//! The log kept in memory for a report (plan-goal6 4.3): the newest lines of what goes to logcat,
//! until the process ends. Text of a disk can be in every line, so each is held to one line and to a
//! length, and all of them to a number and a size.
//!
//! The lock is held only to add a line or to copy the lines, and nothing under it may write to stderr:
//! on Android the thread that empties that pipe takes the lock too.

use std::collections::VecDeque;
use std::fmt;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::Priority;

/// The most lines kept, and the most bytes of their text.
pub const LINES_MAX: usize = 4000;
pub const BYTES_MAX: usize = 256 << 10;
/// The most bytes of one line's text, without the mark that says it was cut.
pub const LINE_MAX: usize = 1000;

/// Whether @c, in a line of text, may begin another line or change the order the line is read in: a
/// control character, a line or paragraph separator, or one of Unicode's bidirectional controls.
pub fn breaks_a_line(c: char) -> bool {
    c.is_control()
        || matches!(
            c,
            '\u{2028}' | '\u{2029}' | '\u{61c}' | '\u{200e}' | '\u{200f}'
                | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'
        )
}

/// @text as one line: what [`breaks_a_line`] is U+FFFD, and what is over [`LINE_MAX`] is cut, which the
/// line says.
pub fn one_line(text: &str) -> String {
    let mut line = String::with_capacity(text.len().min(LINE_MAX));
    for c in text.chars() {
        let c = if breaks_a_line(c) {
            char::REPLACEMENT_CHARACTER
        } else {
            c
        };
        if line.len() + c.len_utf8() > LINE_MAX {
            line.push_str(&format!(" [cut, {} bytes in all]", text.len()));
            break;
        }
        line.push(c);
    }
    line
}

/// Milliseconds since 1970 in UTC; a clock set before that is 1970.
pub fn now() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

/// @millis since 1970 as a date and time in UTC. The days are counted in years that begin in March, so
/// that a leap day is the last of its year (Howard Hinnant's `civil_from_days`).
pub fn utc(millis: u64) -> String {
    const DAY_SECS: u64 = 86_400;
    /// From 1 March of the year 0 to 1970, and of 400, 100, 4 and one years.
    const DAYS_TO_1970: u64 = 719_468;
    const DAYS_400: u64 = 146_097;
    const DAYS_100: u64 = 36_524;
    const DAYS_4: u64 = 1_461;
    const DAYS_1: u64 = 365;
    let secs = millis / 1000;
    let days = secs / DAY_SECS + DAYS_TO_1970;
    let day = days % DAYS_400;
    let year = (day - day / (DAYS_4 - 1) + day / DAYS_100 - day / (DAYS_400 - 1)) / DAYS_1;
    let day = day - (DAYS_1 * year + year / 4 - year / 100);
    // Five months from March on have 153 days, whichever five.
    let month = (5 * day + 2) / 153;
    let day = day - (153 * month + 2) / 5 + 1;
    let (month, next) = if month < 10 {
        (month + 3, 0)
    } else {
        (month - 9, 1)
    };
    let year = days / DAYS_400 * 400 + year + next;
    let (hour, min, sec) = (secs / 3600 % 24, secs / 60 % 60, secs % 60);
    let milli = millis % 1000;
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{min:02}:{sec:02}.{milli:03}Z")
}

/// A line of the log. Shown as its time, its priority's letter and its text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    /// As [`now`].
    pub at: u64,
    pub priority: Priority,
    pub text: Arc<str>,
}

impl Line {
    /// @text, as [`one_line`] has it, logged now.
    pub fn new(priority: Priority, text: &str) -> Line {
        Line {
            at: now(),
            priority,
            text: one_line(text).into(),
        }
    }
}

impl fmt::Display for Line {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let letter = match self.priority {
            Priority::Info => 'I',
            Priority::Warn => 'W',
            Priority::Error => 'E',
        };
        write!(f, "{} {letter} {}", utc(self.at), self.text)
    }
}

/// The newest lines, the oldest first.
#[derive(Debug, Clone, Default)]
pub struct Kept {
    lines: VecDeque<Line>,
    bytes: usize,
    dropped: u64,
}

impl Kept {
    pub const fn new() -> Kept {
        Kept {
            lines: VecDeque::new(),
            bytes: 0,
            dropped: 0,
        }
    }

    pub fn push(&mut self, line: Line) {
        while self.lines.len() >= LINES_MAX || self.bytes + line.text.len() > BYTES_MAX {
            let Some(old) = self.lines.pop_front() else {
                break;
            };
            self.bytes -= old.text.len();
            self.dropped += 1;
        }
        self.bytes += line.text.len();
        self.lines.push_back(line);
    }

    pub fn lines(&self) -> impl ExactSizeIterator<Item = &Line> {
        self.lines.iter()
    }

    /// How many older lines are no longer there.
    pub fn dropped(&self) -> u64 {
        self.dropped
    }
}

static KEPT: Mutex<Kept> = Mutex::new(Kept::new());

/// The log, also after a thread panicked with it: [`Kept`] is whole between any two of its lines.
fn locked() -> MutexGuard<'static, Kept> {
    KEPT.lock().unwrap_or_else(PoisonError::into_inner)
}

/// @text in the log, as one line.
pub(crate) fn keep(priority: Priority, text: &str) {
    let line = Line::new(priority, text);
    locked().push(line);
}

/// A copy of the log as it is now. Waits for no engine call.
pub fn kept() -> Kept {
    locked().clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn filled(texts: impl Iterator<Item = String>) -> Kept {
        let mut kept = Kept::new();
        texts.for_each(|text| kept.push(Line::new(Priority::Info, &text)));
        kept
    }

    #[test]
    fn over_the_number_of_lines_the_oldest_go_and_are_counted() {
        let kept = filled((0..LINES_MAX).map(|n| n.to_string()));
        assert_eq!((kept.lines().len(), kept.dropped()), (LINES_MAX, 0));
        let kept = filled((0..LINES_MAX + 3).map(|n| n.to_string()));
        assert_eq!((kept.lines().len(), kept.dropped()), (LINES_MAX, 3));
        let texts: Vec<&str> = kept.lines().map(|l| &*l.text).collect();
        assert_eq!(texts[0], "3");
        assert_eq!(texts[LINES_MAX - 1], (LINES_MAX + 2).to_string());
    }

    #[test]
    fn over_the_bytes_the_oldest_go_and_are_counted() {
        let pushed = 2 * BYTES_MAX / LINE_MAX;
        let kept = filled((0..pushed).map(|n| format!("{n:0>LINE_MAX$}")));
        let bytes: usize = kept.lines().map(|l| l.text.len()).sum();
        assert_eq!(bytes, kept.bytes);
        assert!(
            bytes <= BYTES_MAX && bytes + LINE_MAX > BYTES_MAX,
            "{bytes}"
        );
        let dropped = usize::try_from(kept.dropped()).expect("a small number");
        assert_eq!(kept.lines().len() + dropped, pushed);
        let last = kept.lines().last().expect("a line");
        assert!(last.text.ends_with(&(pushed - 1).to_string()));
    }

    #[test]
    fn a_long_line_is_cut_between_characters_and_says_so() {
        let whole = "x".repeat(LINE_MAX);
        assert_eq!(one_line(&whole), whole);
        // One byte, then two for each: the limit is inside a character.
        let long = format!("a{}", "\u{e9}".repeat(LINE_MAX));
        let line = one_line(&long);
        let (text, mark) = line.split_once(" [cut, ").expect("a mark");
        assert_eq!(mark, format!("{} bytes in all]", long.len()));
        assert_eq!(text.len(), LINE_MAX - 1);
        assert!(long.starts_with(text));
        // What is put in the place of a character can be longer than it.
        let line = one_line(&"\0".repeat(LINE_MAX));
        assert!(line.len() < LINE_MAX + 40, "{}", line.len());
    }

    #[test]
    fn times_are_utc_dates() {
        for (secs, date) in [
            (0, "1970-01-01T00:00:00.007Z"),
            (951_782_400, "2000-02-29T00:00:00.007Z"),
            (1_798_144_000, "2026-12-24T20:26:40.007Z"),
            (4_107_542_399, "2100-02-28T23:59:59.007Z"),
            (4_107_542_400, "2100-03-01T00:00:00.007Z"),
            (253_402_300_799, "9999-12-31T23:59:59.007Z"),
        ] {
            assert_eq!(utc(secs * 1000 + 7), date);
        }
        assert!(utc(u64::MAX).ends_with('Z'), "no overflow");
        assert!(now() > 1_700_000_000_000, "{}", now());
    }

    #[test]
    fn the_log_goes_on_after_a_panic_with_its_lock() {
        let panicked = std::thread::spawn(|| {
            let _held = KEPT.lock();
            panic!("forced with the lock held");
        });
        panicked.join().expect_err("the panic");
        assert!(KEPT.is_poisoned());
        keep(Priority::Error, "after the panic");
        let kept = kept();
        let line = kept.lines().find(|l| &*l.text == "after the panic");
        let line = line.expect("the line").to_string();
        assert!(line.ends_with("Z E after the panic"), "{line}");
    }
}
