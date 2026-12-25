// SPDX-License-Identifier: GPL-2.0-only
//! The log kept in memory for a report (plan-goal6 4.3): the newest lines of what goes to logcat,
//! until the process ends. Text of a disk can be in every line, so each is held to one line and to a
//! length, and all of them to a size.
//!
//! The lock is held only to add a line or to copy the lines, and nothing under it may write to stderr:
//! on Android the thread that empties that pipe takes the lock too.

use std::collections::VecDeque;
use std::fmt;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::Priority;

/// The most bytes that the lines of one [`Source`] take when they are shown, so also a bound of their number.
pub const ROOM_MAX: usize = 112 << 10;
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
/// line says. "At least", as @text can itself be a piece of a longer line (`log::forward_lines`).
pub fn one_line(text: &str) -> String {
    let mut line = String::with_capacity(text.len().min(LINE_MAX));
    for c in text.chars() {
        let c = if breaks_a_line(c) {
            char::REPLACEMENT_CHARACTER
        } else {
            c
        };
        if line.len() + c.len_utf8() > LINE_MAX {
            line.push_str(&format!(
                " [cut, at least {} characters]",
                text.chars().count()
            ));
            break;
        }
        line.push(c);
    }
    line
}

/// The last millisecond of the year 9999: a date after it is longer.
const LAST: u64 = 253_402_300_799_999;

/// Milliseconds since 1970 in UTC; a clock set before that is 1970, one after [`LAST`] that.
pub fn now() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |d| {
        u64::try_from(d.as_millis()).map_or(LAST, |ms| ms.min(LAST))
    })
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

/// Who wrote a line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// The app: without names of files, contents or the text of a panic.
    App,
    /// Whoever writes to stderr: the engine, the USB code and Rust's panics; and the text of a caught
    /// panic that stderr did not get ([`crate::NAMES_LOGGED`]). It can hold anything.
    Engine,
}

/// A line of the log. Shown as its time, its priority's letter, whose it is if not the app's, and its text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    /// As [`now`].
    pub at: u64,
    pub source: Source,
    pub priority: Priority,
    pub text: Arc<str>,
}

/// The most bytes a line takes when shown beside its text, its line break among them.
const LINE_EXTRA: usize = "2026-12-24T00:00:00.000Z W engine: \n".len();

impl Line {
    /// @text, as [`one_line`] has it, logged now.
    pub fn new(source: Source, priority: Priority, text: &str) -> Line {
        Line {
            at: now(),
            source,
            priority,
            text: one_line(text).into(),
        }
    }

    fn bytes(&self) -> usize {
        LINE_EXTRA + self.text.len()
    }
}

impl fmt::Display for Line {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let letter = match self.priority {
            Priority::Info => 'I',
            Priority::Warn => 'W',
            Priority::Error => 'E',
        };
        let source = match self.source {
            Source::App => "",
            Source::Engine => "engine: ",
        };
        write!(f, "{} {letter} {source}{}", utc(self.at), self.text)
    }
}

/// The newest lines of one [`Source`], the oldest first, each with its number in the whole log.
#[derive(Debug, Clone, Default)]
struct Room {
    lines: VecDeque<(u64, Line)>,
    bytes: usize,
    dropped: u64,
}

impl Room {
    const fn new() -> Room {
        Room {
            lines: VecDeque::new(),
            bytes: 0,
            dropped: 0,
        }
    }

    fn push(&mut self, number: u64, line: Line) {
        while self.bytes + line.bytes() > ROOM_MAX {
            let Some((_, old)) = self.lines.pop_front() else {
                break;
            };
            self.bytes -= old.bytes();
            self.dropped += 1;
        }
        self.bytes += line.bytes();
        self.lines.push_back((number, line));
    }
}

/// The newest lines. Each source has a room of its own, so however much a damaged disk makes the engine
/// write, the app's lines stay.
#[derive(Debug, Clone, Default)]
pub struct Kept {
    app: Room,
    engine: Room,
    pushed: u64,
}

impl Kept {
    pub const fn new() -> Kept {
        Kept {
            app: Room::new(),
            engine: Room::new(),
            pushed: 0,
        }
    }

    pub fn push(&mut self, line: Line) {
        self.pushed += 1;
        let room = match line.source {
            Source::App => &mut self.app,
            Source::Engine => &mut self.engine,
        };
        room.push(self.pushed, line);
    }

    fn room(&self, source: Source) -> &Room {
        match source {
            Source::App => &self.app,
            Source::Engine => &self.engine,
        }
    }

    /// Every line, the oldest first.
    pub fn lines(&self) -> impl ExactSizeIterator<Item = &Line> {
        let mut all: Vec<_> = self.app.lines.iter().chain(&self.engine.lines).collect();
        all.sort_unstable_by_key(|(number, _)| *number);
        all.into_iter().map(|(_, line)| line)
    }

    /// The lines of @source, the oldest first.
    pub fn of(&self, source: Source) -> impl ExactSizeIterator<Item = &Line> {
        self.room(source).lines.iter().map(|(_, line)| line)
    }

    /// How many older lines of @source are no longer there.
    pub fn dropped(&self, source: Source) -> u64 {
        self.room(source).dropped
    }

    /// How many lines @source has written, those dropped among them.
    pub fn written(&self, source: Source) -> u64 {
        self.of(source).len() as u64 + self.dropped(source)
    }
}

static KEPT: Mutex<Kept> = Mutex::new(Kept::new());

/// The log, also after a thread panicked with it: [`Kept`] is whole between any two of its lines.
fn locked() -> MutexGuard<'static, Kept> {
    KEPT.lock().unwrap_or_else(PoisonError::into_inner)
}

/// @text in the log, as one line.
pub(crate) fn keep(source: Source, priority: Priority, text: &str) {
    let line = Line::new(source, priority, text);
    locked().push(line);
}

/// A copy of the log as it is now. Waits for no engine call.
pub fn kept() -> Kept {
    locked().clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A log of the app's lines @texts.
    fn filled(texts: impl Iterator<Item = String>) -> Kept {
        let mut kept = Kept::new();
        texts.for_each(|text| kept.push(Line::new(Source::App, Priority::Info, &text)));
        kept
    }

    /// What the lines take when they are shown.
    fn shown<'a>(lines: impl Iterator<Item = &'a Line>) -> usize {
        lines.map(|l| l.to_string().len() + 1).sum()
    }

    #[test]
    fn over_the_room_the_oldest_lines_go_and_are_counted() {
        for width in [1, 6, LINE_MAX] {
            let pushed = 2 * ROOM_MAX / (LINE_EXTRA + width);
            let kept = filled((0..pushed).map(|n| format!("{n:0>width$}")));
            let (there, dropped) = (kept.of(Source::App).len(), kept.dropped(Source::App));
            assert!(shown(kept.lines()) <= ROOM_MAX, "{width}");
            assert!(kept.app.bytes + LINE_EXTRA + LINE_MAX > ROOM_MAX, "{width}");
            let bytes: usize = kept.lines().map(Line::bytes).sum();
            assert_eq!(kept.app.bytes, bytes, "{width}");
            assert!(dropped > 0, "{width}");
            assert_eq!(there as u64 + dropped, pushed as u64, "{width}");
            assert_eq!(kept.written(Source::App), pushed as u64, "{width}");
            let first = kept.lines().next().expect("a line");
            assert_eq!(first.text.parse::<u64>(), Ok(dropped), "{width}");
            let last = kept.lines().last().expect("a line");
            assert_eq!(last.text.parse::<usize>(), Ok(pushed - 1), "{width}");
        }
    }

    #[test]
    fn a_line_takes_no_more_than_is_counted_for_it() {
        let line = Line::new(Source::Engine, Priority::Warn, "text");
        assert_eq!(line.to_string().len() + 1, line.bytes());
    }

    #[test]
    fn many_messages_of_the_engine_leave_the_apps_lines_and_the_order() {
        let mut kept = Kept::new();
        kept.push(Line::new(Source::App, Priority::Info, "first"));
        for n in 0..ROOM_MAX / LINE_EXTRA {
            kept.push(Line::new(Source::Engine, Priority::Warn, &n.to_string()));
        }
        kept.push(Line::new(Source::App, Priority::Info, "last"));
        assert!(kept.dropped(Source::Engine) > 0);
        assert_eq!(kept.dropped(Source::App), 0);
        let lines: Vec<&Line> = kept.lines().collect();
        let ends = [&*lines[0].text, &*lines[lines.len() - 1].text];
        assert_eq!(ends, ["first", "last"]);
        let between = &lines[1..lines.len() - 1];
        assert!(between.iter().all(|l| l.source == Source::Engine));
    }

    #[test]
    fn a_long_line_is_cut_between_characters_and_says_so() {
        let whole = "x".repeat(LINE_MAX);
        assert_eq!(one_line(&whole), whole);
        // One byte, then two for each: the limit is inside a character.
        let long = format!("a{}", "\u{e9}".repeat(LINE_MAX));
        let line = one_line(&long);
        let (text, mark) = line.split_once(" [cut, ").expect("a mark");
        assert_eq!(mark, format!("at least {} characters]", LINE_MAX + 1));
        assert_eq!(text.len(), LINE_MAX - 1);
        assert!(long.starts_with(text));
        // What is put in the place of a character can be longer than it.
        let line = one_line(&"\0".repeat(LINE_MAX));
        assert!(line.len() < LINE_MAX + 50, "{}", line.len());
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
        keep(Source::App, Priority::Error, "after the panic");
        let kept = kept();
        let line = kept.lines().find(|l| &*l.text == "after the panic");
        let line = line.expect("the line").to_string();
        assert!(line.ends_with("Z E after the panic"), "{line}");
    }
}
