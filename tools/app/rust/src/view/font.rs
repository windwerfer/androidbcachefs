// SPDX-License-Identifier: GPL-2.0-only
//! The device's font for the screens: the app brings none (docs/licences.md).

use std::io::ErrorKind;
use std::path::Path;

use abfs_android_glue::{Priority, log};

const FONTS: &str = "/system/fonts";
/// Android's own text font, then what stood in its place on some devices.
const FIRST: [&str; 4] = [
    "Roboto-Regular.ttf",
    "RobotoStatic-Regular.ttf",
    "NotoSans-Regular.ttf",
    "DroidSans.ttf",
];
/// How the name of a font for plain text ends.
const PLAIN: &str = "Sans-Regular.ttf";

/// The file of the first font there is; None if there is none.
pub(super) fn load() -> Option<Vec<u8>> {
    load_from(Path::new(FONTS))
}

fn load_from(dir: &Path) -> Option<Vec<u8>> {
    let failed = |what: &Path, e: std::io::Error| {
        log(Priority::Warn, &format!("{}: {e}", what.display()));
    };
    let found = match std::fs::read_dir(dir) {
        Ok(entries) => entries
            .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
            .collect(),
        Err(e) => {
            failed(dir, e);
            Vec::new()
        }
    };
    in_order(found).into_iter().find_map(|name| {
        let path = dir.join(name);
        match std::fs::read(&path) {
            Ok(font) => Some(font),
            Err(e) if e.kind() == ErrorKind::NotFound => None,
            Err(e) => {
                failed(&path, e);
                None
            }
        }
    })
}

/// The names to try: [`FIRST`], then the plain ones of @found.
fn in_order(mut found: Vec<String>) -> Vec<String> {
    found.retain(|name| name.ends_with(PLAIN) && !FIRST.contains(&name.as_str()));
    found.sort_unstable();
    FIRST.into_iter().map(String::from).chain(found).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_usual_font_is_first_and_any_plain_one_the_last_resort() {
        let found = ["ZSans-Regular.ttf", "Emoji.ttf", "DroidSans.ttf"];
        let mut found = found.map(String::from).to_vec();
        found.push("ASans-Regular.ttf".into());
        let names = in_order(found);
        assert_eq!(names[..4], FIRST);
        assert_eq!(names[4..], ["ASans-Regular.ttf", "ZSans-Regular.ttf"]);
    }

    #[test]
    fn a_font_that_is_missing_or_not_readable_is_passed_over() {
        let dir = std::env::temp_dir().join(format!("abfs-app-{}-fonts", std::process::id()));
        std::fs::create_dir(&dir).expect("a scratch directory");
        assert_eq!(load_from(&dir), None);
        // Not a file.
        std::fs::create_dir(dir.join(FIRST[0])).expect("a directory");
        std::fs::write(dir.join(FIRST[3]), b"the last").expect("a file");
        assert_eq!(load_from(&dir).as_deref(), Some(&b"the last"[..]));
        std::fs::remove_dir_all(&dir).expect("removing the scratch directory");
        assert_eq!(load_from(&dir), None);
    }
}
