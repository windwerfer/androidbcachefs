// SPDX-License-Identifier: GPL-2.0-only
use super::*;

#[test]
fn fdinfo_flags_are_read_in_octal() {
    assert_eq!(
        fdinfo_flags("pos:\t0\nflags:\t0100000\nmnt_id:\t1\n"),
        Ok(0o100000)
    );
}

#[test]
fn fdinfo_without_a_flags_line_says_so() {
    assert_eq!(
        fdinfo_flags("pos:\t0\nmnt_id:\t1\n"),
        Err("no flags line".to_string())
    );
}

#[test]
fn fdinfo_flags_that_do_not_parse_say_so() {
    let err = fdinfo_flags("flags:\t0100009\n").unwrap_err();
    assert!(
        err.starts_with("flags line \"0100009\" does not parse"),
        "{err}"
    );
}

#[test]
fn no_source_is_named_as_such() {
    let err = open_engine(&[], None)
        .err()
        .expect("an empty list opens nothing");
    assert_eq!(err, "no block source to open");
}
