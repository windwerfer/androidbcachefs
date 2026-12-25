// SPDX-License-Identifier: GPL-2.0-only
//! Logcat, and the process's stderr sent there (docs/gaps.md G22).

use std::ffi::CStr;
#[cfg(target_os = "android")]
use std::ffi::CString;
use std::io::{self, Read};
#[cfg(target_os = "android")]
use std::sync::Arc;
use std::sync::OnceLock;
#[cfg(target_os = "android")]
use std::thread;

use crate::kept::{Source, keep};

/// The library's logcat tag, the first one [`start`] was given.
pub(crate) static TAG: OnceLock<&'static CStr> = OnceLock::new();

/// What every JNI call does first: name this library @tag in logcat (the first call's tag
/// stays), and on Android send the process's stderr there, once.
pub fn start(tag: &'static CStr) {
    TAG.get_or_init(|| tag);
    #[cfg(target_os = "android")]
    stderr_to_logcat();
}

/// Android's log priorities (`android/log.h`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Priority {
    Info = 4,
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

/// @line logged: in logcat, and in the log kept in memory ([`crate::kept()`]).
pub fn log(prio: Priority, line: &str) {
    log_apart(prio, line, line);
}

/// @line in logcat, and @kept in its place in the log kept in memory: for a line with what must not get
/// into a report.
pub fn log_apart(prio: Priority, line: &str, kept: &str) {
    keep(Source::App, prio, kept);
    to_logcat(prio, line);
}

/// @line to logcat alone, under the library's tag (a NUL in it becomes `?`); to stderr off Android.
pub fn to_logcat(prio: Priority, line: &str) {
    #[cfg(target_os = "android")]
    {
        let text = CString::new(line.replace('\0', "?")).expect("NULs were replaced");
        // SAFETY: two NUL-terminated strings that outlive the call. The return value says only
        // whether logd took the line; there is nowhere else to report that.
        unsafe {
            __android_log_write(
                prio as std::ffi::c_int,
                crate::tag().as_ptr(),
                text.as_ptr(),
            )
        };
    }
    #[cfg(not(target_os = "android"))]
    eprintln!("{} {}: {line}", crate::tag().to_string_lossy(), prio as i32);
}

/// @e logged as an error; returned, for the screen.
pub fn log_error(e: String) -> String {
    log(Priority::Error, &e);
    e
}

/// The longest text sent to logcat as one entry, in bytes: logd keeps a little over 4000 bytes of
/// an entry (`LOGGER_ENTRY_MAX_PAYLOAD`, 4068, holds the tag and the text).
pub const LOG_TEXT_MAX: usize = 4000;
/// The longest UTF-8 encoding of one character, in bytes.
const UTF8_CHAR_MAX: usize = 4;

/// Every line of @input to @sink, until @input ends: without its `\n`, invalid UTF-8 replaced,
/// empty lines dropped, a line longer than [`LOG_TEXT_MAX`] in pieces (cut before a character
/// where one starts near the limit), and a last line without `\n` at the end. An error from
/// @input other than `Interrupted` ends it, after what was read is sent.
pub fn forward_lines(mut input: impl Read, mut sink: impl FnMut(&str)) -> io::Result<()> {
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

/// Where the first piece of @line, longer than [`LOG_TEXT_MAX`], ends: before the character that
/// starts last within the limit, or at the limit if none starts near it.
fn piece_end(line: &[u8]) -> usize {
    let is_continuation = |b: u8| b & 0b1100_0000 == 0b1000_0000;
    (LOG_TEXT_MAX + 1 - UTF8_CHAR_MAX..=LOG_TEXT_MAX)
        .rev()
        .find(|&cut| !is_continuation(line[cut]))
        .unwrap_or(LOG_TEXT_MAX)
}

fn send_line(line: &[u8], sink: &mut impl FnMut(&str)) {
    if !line.is_empty() {
        sink(&String::from_utf8_lossy(line));
    }
}

/// Every line of @stderr logged as the engine's, until it ends: see [`forward_lines`].
pub fn log_stderr(stderr: impl Read) -> io::Result<()> {
    forward_lines(stderr, |line| {
        keep(Source::Engine, Priority::Warn, line);
        to_logcat(Priority::Warn, &format!("stderr: {line}"));
    })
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
    let ended = log_stderr(&mut reader);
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

#[cfg(test)]
mod tests {
    use super::*;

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
    fn no_text_on_stderr_looks_like_a_line_of_the_apps() {
        let mut input = b"hostile one\r\x1b[2K\xff\0\n".to_vec();
        input.extend_from_slice(b"2026-12-24T00:00:00.000Z E hostile two\n");
        input.extend_from_slice("hostile \u{202e}\u{2028}three".as_bytes());
        log_stderr(Reads([Ok(input)].into())).expect("the end");
        let kept = crate::kept();
        let lines: Vec<String> = kept
            .lines()
            .filter(|l| l.text.contains("hostile"))
            .map(|l| l.to_string())
            .collect();
        let texts: Vec<&str> = lines
            .iter()
            .map(|l| l.split_once("Z W engine: ").expect("where it is from").1)
            .collect();
        assert_eq!(
            texts,
            [
                "hostile one\u{fffd}\u{fffd}[2K\u{fffd}\u{fffd}",
                "2026-12-24T00:00:00.000Z E hostile two",
                "hostile \u{fffd}\u{fffd}three",
            ]
        );
    }

    #[test]
    fn a_piece_of_a_long_line_does_not_say_how_long_the_line_was() {
        let long = format!("piece{}", "x".repeat(3 * LOG_TEXT_MAX));
        log_stderr(long.as_bytes()).expect("the end");
        let kept = crate::kept();
        let first = kept.lines().find(|l| l.text.starts_with("piecex"));
        let text = &first.expect("the first piece").text;
        let mark = format!(" [cut, at least {LOG_TEXT_MAX} characters]");
        assert!(text.ends_with(&mark), "{text}");
    }

    #[test]
    fn a_report_gets_the_line_meant_for_it() {
        log_apart(
            Priority::Error,
            "apart: of secret.txt",
            "apart: of an entry",
        );
        let kept = crate::kept();
        let apart = kept.lines().filter(|l| l.text.starts_with("apart: "));
        let texts: Vec<&str> = apart.map(|l| &*l.text).collect();
        assert_eq!(texts, ["apart: of an entry"]);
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
}
