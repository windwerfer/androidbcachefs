// SPDX-License-Identifier: GPL-2.0-only
//! The part of the crates.io crate `unicode-general-category` that epaint uses, asked of
//! `unicode-properties`. No table of our own; scripts/egui-helper-check.sh compares it with the
//! original.

pub use unicode_properties::GeneralCategory;
use unicode_properties::UnicodeGeneralCategory;

pub fn get_general_category(c: char) -> GeneralCategory {
    c.general_category()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn combining_marks_are_told_from_other_characters() {
        for (c, category) in [
            ('\u{301}', GeneralCategory::NonspacingMark),
            ('\u{903}', GeneralCategory::SpacingMark),
            ('\u{20dd}', GeneralCategory::EnclosingMark),
            ('a', GeneralCategory::LowercaseLetter),
            ('\u{e4}', GeneralCategory::LowercaseLetter),
            ('\u{4e00}', GeneralCategory::OtherLetter),
            (' ', GeneralCategory::SpaceSeparator),
            (char::MAX, GeneralCategory::Unassigned),
        ] {
            assert_eq!(get_general_category(c), category, "{c:?}");
        }
    }
}
