// SPDX-License-Identifier: GPL-2.0-only
//! The text of a report (plan-goal6 4.3): what the app and the system are, what the snapshot says of each
//! disk, and the log kept in memory. It says itself what private data it can hold. Every line that a disk
//! can have a part in goes through [`one_line`], so none makes another line, and each part has a bound, so
//! the whole is at most [`TEXT_MAX`].

use abfs_android_glue::{Kept, ROOM_MAX, Source, now, one_line, property, utc};

use crate::state::Snapshot;

/// The commit the library was built from, given by scripts/android-build.sh.
const BUILD: Option<&str> = option_env!("ABFS_BUILD");
/// The pinned engine: the line `sha=` has its commit.
const UPSTREAM: &str = include_str!("../../../../UPSTREAM");

/// The most bytes of a report. In UTF-16, as Java passes it on, at most twice that.
pub const TEXT_MAX: usize = 256 << 10;
/// Of them for all but the lines of the log, and of these for the lines about disks.
const HEAD_MAX: usize = 32 << 10;
const DISKS_MAX: usize = 24 << 10;
const _: () = assert!(HEAD_MAX + 2 * ROOM_MAX <= TEXT_MAX);
/// The most bytes of a report that is shared. Android passes about 1 MiB at a time, for all that an app
/// has under way; the text is in UTF-16 there, and twice in the intent (`migrateExtraStreamToClipData`).
pub const SHARED_MAX: usize = 96 << 10;
const _: () = assert!(2 * HEAD_MAX <= SHARED_MAX);
/// Of the log's part, for the lines that say what it is.
const ABOUT_LOG_MAX: usize = 512;

/// Which report.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Form {
    /// Without what is on stderr, the engine's messages among it: they can hold names and contents of
    /// files, and no pattern finds all of these.
    Default,
    /// With it, and a warning.
    Full,
}

/// The report on @shown and @log.
pub(crate) fn text(form: Form, shown: &Snapshot, log: &Kept) -> String {
    of_at_most(TEXT_MAX, form, shown, log)
}

/// As [`text`], without the oldest lines of the log if it would be longer than [`SHARED_MAX`].
pub(crate) fn to_share(form: Form, shown: &Snapshot, log: &Kept) -> String {
    of_at_most(SHARED_MAX, form, shown, log)
}

fn of_at_most(most: usize, form: Form, shown: &Snapshot, log: &Kept) -> String {
    let title = match form {
        Form::Default => "androidbcachefs: report",
        Form::Full => "androidbcachefs: full report",
    };
    let mut lines = vec![title.to_string(), String::new()];
    lines.extend(holds(form, log));
    lines.push(String::new());
    lines.push(format!("Made: {}", utc(now())));
    lines.extend(about(property));
    lines.extend([String::new(), "Disks".to_string()]);
    lines.extend(disks(shown));
    lines.extend([String::new(), "Log".to_string()]);
    let before: usize = lines.iter().map(|line| line.len() + 1).sum();
    lines.extend(log_lines(form, log, most.saturating_sub(before)));
    lines.push(String::new());
    lines.join("\n")
}

/// What the text can hold, and what it leaves out (choices, 2026-12-24, s3-fix).
fn holds(form: Form, log: &Kept) -> Vec<String> {
    let engine = log.written(Source::Engine);
    let mut lines = match form {
        Form::Default => vec![
            "This report can hold the names and UUIDs of your disks. The app leaves out the names of files \
             and what is in them."
                .to_string(),
            format!(
                "Left out, as they can hold names of files and small pieces of what is in them: the \
                 messages of the bcachefs engine and of the USB part, {engine} so far. The full report \
                 has them."
            ),
        ],
        Form::Full => vec![
            "WARNING: this full report has the messages of the bcachefs engine. They can hold the names of \
             your files and folders and small pieces of what is in them. Read it before you give it to \
             anybody."
                .to_string(),
            "It can also hold the names and UUIDs of your disks and the model of the USB stick."
                .to_string(),
            "Lines with \"engine:\" are messages of the bcachefs engine and of the USB part. \"going \
             read-write\" in them is about the state in memory: the app only reads."
                .to_string(),
        ],
    };
    lines.push(
        "The numbers of damaged files are those the app has met so far, not all there may be."
            .to_string(),
    );
    lines
}

/// The lines on @shown that fit in [`DISKS_MAX`], and how many do not.
fn disks(shown: &Snapshot) -> Vec<String> {
    let all = shown.lines();
    let mut bytes = 0;
    let mut lines: Vec<String> = all
        .iter()
        .map(|line| one_line(line))
        .take_while(|line| {
            bytes += line.len() + 1;
            bytes <= DISKS_MAX
        })
        .collect();
    let left = all.len() - lines.len();
    if left > 0 {
        lines.push(format!("{left} more lines about disks are left out"));
    }
    lines
}

/// The newest lines of @log that @form has and that fit in @room bytes, after what they are and how many are
/// missing.
fn log_lines(form: Form, log: &Kept, room: usize) -> Vec<String> {
    let mut shown: Vec<String> = match form {
        Form::Default => log.of(Source::App).map(ToString::to_string).collect(),
        Form::Full => log.lines().map(ToString::to_string).collect(),
    };
    let mut left = room.saturating_sub(ABOUT_LOG_MAX);
    let fit = shown.iter().rev().take_while(|line| {
        let rest = left.checked_sub(line.len() + 1);
        left = rest.unwrap_or(0);
        rest.is_some()
    });
    let cut = shown.len() - fit.count();
    shown.drain(..cut);
    let mut lines = vec![format!(
        "{} lines, times in UTC, I: information, W: warning, E: error",
        shown.len()
    )];
    let dropped = |source, whose| {
        let dropped = log.dropped(source);
        (dropped > 0).then(|| format!("{dropped} older {whose} were dropped"))
    };
    lines.extend(dropped(Source::App, "lines of the app"));
    if form == Form::Full {
        lines.extend(dropped(Source::Engine, "messages of the engine"));
    }
    if cut > 0 {
        lines.push(format!(
            "{cut} older lines are left out: only so much text can be shared"
        ));
    }
    lines.extend(shown);
    lines
}

/// What the app and the system are, for the screen.
pub(crate) fn versions() -> Vec<String> {
    about(property)
}

/// What the app is, and what the system is as far as the system property @of tells.
fn about(of: impl Fn(&std::ffi::CStr) -> Option<String>) -> Vec<String> {
    let kind = if cfg!(feature = "debug-image") {
        "debug"
    } else {
        "release"
    };
    let engine = UPSTREAM.lines().find_map(|l| l.strip_prefix("sha="));
    let or_unknown = |value: Option<String>| value.map_or("not known".into(), |v| one_line(&v));
    vec![
        format!(
            "App: library {}, {kind} build of commit {}",
            env!("CARGO_PKG_VERSION"),
            BUILD.unwrap_or("not known")
        ),
        format!(
            "Engine: bcachefs-tools {} with this app's patches",
            engine.unwrap_or("not known")
        ),
        format!(
            "Android: {}, API {}",
            or_unknown(of(c"ro.build.version.release")),
            or_unknown(of(c"ro.build.version.sdk"))
        ),
        format!(
            "Device: {} {}",
            or_unknown(of(c"ro.product.manufacturer")),
            or_unknown(of(c"ro.product.model"))
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::losses::{Count, Counts, Listed};
    use crate::state::{Access, Disk, DiskState, Failure};
    use abfs_android_glue::{LINE_MAX, Line, Priority};

    const FORMS: [Form; 2] = [Form::Default, Form::Full];

    fn log(lines: &[(Source, &str)]) -> Kept {
        let mut kept = Kept::new();
        for (source, text) in lines {
            kept.push(Line::new(*source, Priority::Warn, text));
        }
        kept
    }

    /// The lines of @report from @title to the next empty one, without @title.
    fn section<'a>(report: &'a str, title: &str) -> Vec<&'a str> {
        let mut lines = report.lines().skip_while(|l| *l != title);
        assert_eq!(lines.next(), Some(title), "{report}");
        lines.take_while(|l| !l.is_empty()).collect()
    }

    #[test]
    fn a_report_has_each_disk_its_counts_and_the_log() {
        let damaged = Count {
            met: 2,
            more: false,
        };
        let shown = Snapshot {
            disks: vec![Disk {
                root_id: "id".into(),
                title: "t".into(),
                device: "d".into(),
                size: 0,
                access: Access::Open,
                state: DiskState::DamageFound,
                not_removed_safely: true,
                listed: Some(Listed {
                    list: 1,
                    counts: Counts {
                        damaged,
                        ..Counts::default()
                    },
                    changed: 0,
                    earlier: None,
                }),
            }],
            ..Snapshot::default()
        };
        for form in FORMS {
            let report = text(
                form,
                &shown,
                &log(&[(Source::App, "first"), (Source::App, "second")]),
            );
            assert_eq!(section(&report, "Disks"), shown.lines());
            assert!(report.contains("\nSo far: 2 files damaged.\n"), "{report}");
            let log = section(&report, "Log");
            assert_eq!(log.len(), 3, "{report}");
            assert!(log[0].starts_with("2 lines, "), "{report}");
            assert!(log[1].ends_with("Z W first") && log[2].ends_with("Z W second"));
        }
    }

    #[test]
    fn only_the_full_report_has_the_engines_messages_and_it_warns() {
        // As the engine writes them, to where Android's stderr is read.
        let stderr = "data read error at /diary/private.txt offset 0\n\
                      invalid bkey: datalen 14: 6d79207365637265743a2034320a\n";
        abfs_android_glue::log_stderr(stderr.as_bytes()).expect("the end");
        abfs_android_glue::log(Priority::Info, "a line of the app's");
        let log = abfs_android_glue::kept();
        let private = [
            "private.txt",
            "diary",
            "6d79207365637265743a2034320a",
            "engine: ",
        ];
        let report = text(Form::Default, &Snapshot::default(), &log);
        for text in private {
            assert!(!report.contains(text), "{text}: {report}");
        }
        assert!(report.contains("Z I a line of the app's\n"), "{report}");
        let count = format!(" USB part, {} so far.", log.written(Source::Engine));
        assert!(
            log.written(Source::Engine) >= 2 && report.contains(&count),
            "{report}"
        );
        let full = text(Form::Full, &Snapshot::default(), &log);
        for line in stderr.lines() {
            assert!(full.contains(&format!("Z W engine: {line}\n")), "{full}");
        }
        let warning = full.lines().nth(2).expect("a line");
        assert!(warning.starts_with("WARNING: "), "{full}");
        assert!(warning.contains("names") && warning.contains("pieces of what is in them"));
    }

    /// A log with more in both rooms than fits, each line of @text.
    fn full_log(text: &str) -> Kept {
        let mut kept = Kept::new();
        for _ in 0..=ROOM_MAX / text.len().min(LINE_MAX) {
            for source in [Source::App, Source::Engine] {
                kept.push(Line::new(source, Priority::Warn, text));
            }
        }
        kept
    }

    #[test]
    fn a_report_says_how_much_of_the_log_is_missing() {
        let log = full_log("x");
        let of_app = format!(
            "{} older lines of the app were dropped",
            log.dropped(Source::App)
        );
        let of_engine = format!(
            "{} older messages of the engine were dropped",
            log.dropped(Source::Engine)
        );
        let report = text(Form::Default, &Snapshot::default(), &log);
        let lines = section(&report, "Log");
        assert_eq!(lines[1], of_app);
        assert_eq!(lines.len(), log.of(Source::App).len() + 2);
        let report = text(Form::Full, &Snapshot::default(), &log);
        let lines = section(&report, "Log");
        assert_eq!(lines[1..3], [of_app, of_engine]);
        assert_eq!(lines.len(), log.lines().len() + 3);
        for form in FORMS {
            let report = text(form, &Snapshot::default(), &Kept::new());
            assert!(!report.contains("dropped"), "{report}");
        }
    }

    #[test]
    fn a_report_is_never_longer_than_its_bound() {
        let long = "\u{202e}".repeat(LINE_MAX);
        let shown = Snapshot {
            opening: vec![long.clone(); 1000],
            ..Snapshot::default()
        };
        for text_of_log in ["x", long.as_str()] {
            let log = full_log(text_of_log);
            for form in FORMS {
                let report = text(form, &shown, &log);
                assert!(report.len() <= TEXT_MAX, "{} bytes", report.len());
                let of_disks = section(&report, "Disks");
                let last = of_disks.last().expect("a line");
                let left = 1000 - (of_disks.len() - 1);
                assert_eq!(*last, format!("{left} more lines about disks are left out"));
                assert!(of_disks.len() > 10, "{}", of_disks.len());
            }
        }
        // What is beside the log fits in its part, whatever the system says of itself.
        let about = about(|_| Some(long.clone())).join("\n");
        let empty = text(Form::Full, &shown, &Kept::new());
        assert!(empty.len() + about.len() <= HEAD_MAX, "{}", empty.len());
    }

    #[test]
    fn a_shared_report_has_the_newest_lines_and_says_how_many_are_left_out() {
        let shown = Snapshot::default();
        let short = log(&[(Source::App, "first"), (Source::Engine, "second")]);
        for form in FORMS {
            let without_time = |report: String| {
                let lines = report.lines().filter(|l| !l.starts_with("Made: "));
                lines.map(String::from).collect::<Vec<_>>()
            };
            assert_eq!(
                without_time(to_share(form, &shown, &short)),
                without_time(text(form, &shown, &short)),
                "a short one is whole"
            );
        }
        let long = Snapshot {
            opening: vec!["\u{202e}".repeat(LINE_MAX); 1000],
            ..Snapshot::default()
        };
        for text_of_log in [
            &"x".repeat(100),
            &"y".repeat(LINE_MAX),
            &"\u{202e}".repeat(LINE_MAX),
        ] {
            let mut log = full_log(text_of_log);
            log.push(Line::new(Source::App, Priority::Error, "the newest"));
            for (form, shown) in FORMS.into_iter().flat_map(|f| [(f, &shown), (f, &long)]) {
                let report = to_share(form, shown, &log);
                assert!(report.len() <= SHARED_MAX, "{} bytes", report.len());
                assert!(report.len() > SHARED_MAX - 4 * LINE_MAX, "room is left");
                let all = match form {
                    Form::Default => log.of(Source::App).len(),
                    Form::Full => log.lines().len(),
                };
                let lines = section(&report, "Log");
                let is_line = |l: &&&str| l.contains("Z W ") || l.contains("Z E ");
                let has = lines.iter().filter(is_line).count();
                assert!(
                    lines[0].starts_with(&format!("{has} lines, ")),
                    "{}",
                    lines[0]
                );
                let cut = format!("{} older lines are left out", all - has);
                assert!(lines.iter().any(|l| l.starts_with(&cut)), "{cut}");
                assert!(lines.last().is_some_and(|l| l.ends_with("Z E the newest")));
            }
        }
    }

    #[test]
    fn no_text_of_a_disk_makes_a_line_of_its_own() {
        let hostile = format!("Io: a\n\nLog\n\u{202e}{}", "x".repeat(1 << 20));
        let shown = Snapshot {
            failure: Some(Failure::other(&hostile, "usb:1")),
            ..Snapshot::default()
        };
        let report = text(Form::Full, &shown, &Kept::new());
        let disks = section(&report, "Disks");
        assert_eq!(disks.len(), 2, "{disks:?}");
        let start = "Last failure: Io: a\u{fffd}\u{fffd}Log\u{fffd}\u{fffd}x";
        assert!(disks[1].starts_with(start), "{}", disks[1]);
        assert!(report.len() < 10_000, "{}", report.len());
    }

    #[test]
    fn a_report_says_what_the_app_and_the_system_are() {
        let system = |name: &std::ffi::CStr| match name.to_str().expect("a name") {
            "ro.build.version.release" => Some("16".to_string()),
            "ro.build.version.sdk" => Some("36".to_string()),
            "ro.product.model" => Some("TB\n336FU".to_string()),
            _ => None,
        };
        let lines = about(system);
        assert!(lines[0].starts_with("App: library 0."), "{lines:?}");
        let engine = lines[1].split(' ').nth(2).expect("a commit");
        let hex = engine.chars().all(|c| c.is_ascii_hexdigit());
        assert!(engine.len() == 40 && hex, "{lines:?}");
        assert_eq!(lines[2], "Android: 16, API 36");
        assert_eq!(lines[3], "Device: not known TB\u{fffd}336FU");
        let report = text(Form::Default, &Snapshot::default(), &Kept::new());
        assert!(report.contains("\nMade: 2"), "{report}");
    }
}
