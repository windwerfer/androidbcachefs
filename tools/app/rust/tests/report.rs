// SPDX-License-Identifier: GPL-2.0-only
//! The report (plan-goal6 S3) of the smoke image once data of a file arrives damaged, after the stick is
//! gone, and after it is closed; and that of an app whose engine stopped. The first is ignored unless run
//! with `--ignored`, as it needs the image: scripts/host-smoke.sh makes it and runs this with
//! `ABFS_APP_IMAGES` set to the images' directory. The second stops the engine of its process for good, so
//! the two are never run together.

use std::sync::{Arc, Mutex};

use abfs_android_glue::{log_stderr, run};
use abfs_app::api;
use abfs_app::error::Kind;
use abfs_app::report::Form;
use abfs_block_source::FileSource;
use bcachefs_kernel::os::block_source::SourceError;

mod acting;
mod disks;

use acting::{Act, Acting, every, find};
use disks::{images, named};

const FILE: &str = "large-5m.bin";
const FOUND: &str = "Damage found while reading. Copy your files to another disk before you try to repair \
    this one.";
const COUNTED: &str = "So far: 1 file damaged.";

/// The default report now: every line below its log is one of the log, and no file is named.
fn report() -> String {
    let report = api::report(Form::Default);
    let (_, log) = report.split_once("\nLog\n").expect("a log");
    for line in log.lines().skip(1) {
        let date = line.as_bytes().get(..24).expect("a time");
        assert_eq!((date[10], date[23]), (b'T', b'Z'), "{line}");
    }
    assert!(!report.contains(FILE), "{report}");
    report
}

#[test]
#[ignore = "needs the images of scripts/make-test-image.sh; scripts/host-smoke.sh runs it"]
fn the_report_of_a_damaged_disk() {
    let rule = Arc::new(Mutex::new(every(Act::Pass)));
    let source = Acting {
        image: FileSource::open(&images().join("smoke/smoke.img")).unwrap(),
        rule: Arc::clone(&rule),
    };
    let root = api::open_source(named(Arc::new(source)), "report".into()).unwrap();
    let handle = api::open(find(&root, FILE), "r").unwrap().handle;
    let sound = report();
    assert!(sound.contains(" on report: open, read-only\nNo damage recorded."));
    assert!(!sound.contains("So far: "), "{sound}");
    assert!(sound.contains(&format!("Z I report: opened, root {root}\n")));
    println!("report: sound: ok");

    *rule.lock().unwrap() = every(Act::Flip);
    let e = api::read(handle, 0, 4096).expect_err("damaged data");
    assert_eq!(e.kind, Kind::Damaged, "{e}");
    // As the JNI layer does with an error it throws.
    e.log();
    let damaged = report();
    let state = format!(" on report: open, read-only\n{FOUND}\n{COUNTED}\n");
    assert!(damaged.contains(&state), "{damaged}");
    assert!(damaged.contains("Z E Damaged: "), "{damaged}");
    let (_, log) = damaged.split_once("\nLog\n").expect("a log");
    assert!(log.contains("Z W "), "the sign of damage: {log}");
    println!("report: damaged: ok");

    // How a test on a device asks for it: a name that is refused opens nothing and changes no state.
    let message = format!("data read error at /{FILE} offset 0");
    log_stderr(message.as_bytes()).unwrap();
    report();
    let dir = std::env::temp_dir().join(format!("abfs-report-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let before = api::snapshot();
    let e = api::open_image(&dir, ".").expect_err("no plain file name");
    assert_eq!(e.kind, Kind::Unsupported, "{e}");
    api::write_report(&dir).unwrap();
    assert_eq!(api::snapshot(), before);
    let written = std::fs::read_to_string(dir.join(api::REPORT)).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(written.contains(&state), "{written}");
    let engine = format!("Z W engine: {message}\n");
    assert!(written.contains(&engine), "the full one: {written}");
    println!("report: as a file: ok");

    *rule.lock().unwrap() = every(Act::Fail(SourceError::Gone));
    api::read(handle, 1 << 20, 4096).expect_err("gone");
    let gone = report();
    let (_, of_disk) = gone.split_once(" on report: gone: ").expect("gone");
    let of_disk: Vec<&str> = of_disk.lines().skip(1).take(2).collect();
    assert_eq!(of_disk, [FOUND, COUNTED], "{gone}");
    api::close(root.clone()).unwrap();
    let closed = report();
    let state = format!(" on report: closed\n{FOUND}\n{COUNTED}\n");
    assert!(closed.contains(&state), "{closed}");
    assert!(closed.contains(&format!("Z I root {root}: closed\n")));
    println!("report: gone and closed: ok");
    println!("report: passed");
}

#[test]
fn an_app_whose_engine_stopped_still_has_its_report() {
    run(|| panic!("a key of a disk\nin a job")).expect_err("the panic");
    let e = api::roots(None).expect_err("a stopped engine");
    assert_eq!(e.kind, Kind::Internal, "{e}");
    e.log();
    let report = report();
    // Of the disks and in the log: that it was, and where, but not its text.
    let stopped = "earlier panic (panic at rust/tests/report.rs:";
    assert_eq!(report.matches(stopped).count(), 2, "{report}");
    assert_eq!(report.matches("; restart the app").count(), 2, "{report}");
    assert!(!report.contains("a key of a disk"), "{report}");
}
