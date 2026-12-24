// SPDX-License-Identifier: GPL-2.0-only
//! The text of a report (plan-goal6 4.3): what the app and the system are, what the snapshot says of each
//! disk, and the log kept in memory. It says itself what private data it can hold. Every line that a disk
//! can have a part in goes through [`one_line`], so none makes another line or grows without end.

use abfs_android_glue::{Kept, now, one_line, property, utc};

use crate::state::Snapshot;

/// The commit the library was built from, given by scripts/android-build.sh.
const BUILD: Option<&str> = option_env!("ABFS_BUILD");
/// The pinned engine: the line `sha=` has its commit.
const UPSTREAM: &str = include_str!("../../../../UPSTREAM");

/// What the text can hold, and what it leaves out (choices, 2026-12-24, s3-log).
const HOLDS: [&str; 5] = [
    "This text can hold the names and UUIDs of your disks and the model of the USB stick.",
    "The app's own lines leave out the names of files: they say \"an entry\" or a number. Of damaged files \
     only the number is here, not which they are.",
    "Lines with \"stderr:\" are passed on as they were written and can name files.",
    "No content of a file and no passphrase is in it.",
    "The app only reads. \"going read-write\" in the log is about the state in memory.",
];

/// The report on @shown and @log.
pub(crate) fn text(shown: &Snapshot, log: &Kept) -> String {
    let mut lines = vec!["androidbcachefs: report".to_string(), String::new()];
    lines.extend(about(property));
    lines.push(String::new());
    lines.extend(HOLDS.map(String::from));
    lines.extend([String::new(), "Disks".to_string()]);
    lines.extend(shown.lines().iter().map(|line| one_line(line)));
    lines.extend([String::new(), "Log".to_string()]);
    lines.push(format!(
        "{} lines, times in UTC, I: information, W: warning, E: error",
        log.lines().len()
    ));
    if log.dropped() > 0 {
        lines.push(format!("{} older lines were dropped", log.dropped()));
    }
    lines.extend(log.lines().map(ToString::to_string));
    lines.push(String::new());
    lines.join("\n")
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
        format!("Made: {}", utc(now())),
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
    use abfs_android_glue::{LINES_MAX, Line, Priority};

    fn log(texts: &[&str]) -> Kept {
        let mut kept = Kept::new();
        for text in texts {
            kept.push(Line::new(Priority::Warn, text));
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
                access: Access::Open,
                state: DiskState::DamageFound,
                not_removed_safely: true,
                listed: Some(Listed {
                    list: 1,
                    counts: Counts {
                        damaged,
                        ..Counts::default()
                    },
                    earlier: None,
                }),
            }],
            ..Snapshot::default()
        };
        let report = text(&shown, &log(&["first", "second"]));
        assert_eq!(section(&report, "Disks"), shown.lines());
        assert!(report.contains("\nSo far: 2 files damaged.\n"), "{report}");
        let log = section(&report, "Log");
        assert_eq!(log.len(), 3, "{report}");
        assert!(log[0].starts_with("2 lines, "), "{report}");
        assert!(log[1].ends_with("Z W first") && log[2].ends_with("Z W second"));
        for holds in HOLDS {
            assert!(report.contains(holds), "{holds}");
        }
    }

    #[test]
    fn a_report_says_how_much_of_the_log_is_missing() {
        let full = vec!["x"; LINES_MAX + 7];
        let report = text(&Snapshot::default(), &log(&full));
        let lines = section(&report, "Log");
        assert_eq!(lines[1], "7 older lines were dropped");
        assert_eq!(lines.len(), LINES_MAX + 2);
        let report = text(&Snapshot::default(), &log(&["x"]));
        assert!(!report.contains("dropped"), "{report}");
    }

    #[test]
    fn no_text_of_a_disk_makes_a_line_of_its_own() {
        let hostile = format!("Io: a\n\nLog\n\u{202e}{}", "x".repeat(1 << 20));
        let shown = Snapshot {
            failure: Some(Failure::Other(hostile)),
            ..Snapshot::default()
        };
        let report = text(&shown, &Kept::new());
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
        assert!(lines[0].starts_with("Made: 2"), "{lines:?}");
        assert!(lines[1].starts_with("App: library 0."), "{lines:?}");
        let engine = lines[2].split(' ').nth(2).expect("a commit");
        let hex = engine.chars().all(|c| c.is_ascii_hexdigit());
        assert!(engine.len() == 40 && hex, "{lines:?}");
        assert_eq!(lines[3], "Android: 16, API 36");
        assert_eq!(lines[4], "Device: not known TB\u{fffd}336FU");
    }
}
