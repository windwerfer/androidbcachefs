// SPDX-License-Identifier: GPL-2.0-only
//! The rescue place of a disk (docs/agents/plan-damage.md, D8): a second root in other apps with the files
//! that the normal one refuses. What a file is called there, how it is given out, and what one read of it
//! did not get. On only while the user has it on, for one open of a disk that is known to be damaged or
//! that could not be read whole.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use abfs_fs_read::{DoubtKind, Gaps, Ranges};

use crate::error::{AppError, Kind};
use crate::losses::Missing;

/// How damaged files are rescued. The ids of the place name it, so that one handed out before a change never
/// gives another kind.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Choice {
    /// Zeroes at their place for what cannot be had.
    #[default]
    Zeroes,
}

impl Choice {
    /// Its word in an id.
    pub(crate) fn word(self) -> &'static str {
        match self {
            Choice::Zeroes => "zeroes",
        }
    }

    pub(crate) fn of_word(word: &str) -> Option<Choice> {
        [Choice::Zeroes].into_iter().find(|c| c.word() == word)
    }

    /// The id of the root that the place of the disk with the root @disk has. No root id of a disk is like it.
    pub fn root_id(self, disk: &str) -> String {
        format!("{disk}:{}", self.word())
    }
}

/// The rescue place as the user has it on.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Rescue {
    pub choice: Choice,
    /// It shows all files, not only those of which something is known to be wrong or not verified.
    pub all: bool,
}

/// That a disk can have the place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Offer {
    /// The disk's own root.
    pub root_id: String,
    /// This open of the disk, for [`crate::api::set_rescue`]: another one has another number.
    pub open: u64,
    /// None: it is off.
    pub on: Option<Rescue>,
}

/// The places that are on, by the number of the disk's open. Held for a moment only, never over a call of
/// the engine.
pub(crate) type Switches = Mutex<HashMap<u64, Rescue>>;

pub(crate) fn locked(switches: &Switches) -> MutexGuard<'_, HashMap<u64, Rescue>> {
    switches.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The most bytes of a file's name on Linux and Android.
const NAME_MAX: usize = 255;
/// A longer end of a name behind its last dot is none that says what the file is.
const ENDING_MAX: usize = 32;

/// As what the place names a document. Its id says it too, so that a file is given out as it was named, whatever
/// was found since.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Named {
    Folder,
    /// Nothing is known to be wrong: its own name, and a read that fails is an error.
    Whole,
    /// `photo.unverified.jpg`: read as [`Named::Whole`].
    Unverified,
    /// `photo.jpg.incomplete`: what cannot be had is given as [`Choice`] says.
    Incomplete,
}

impl Named {
    const ALL: [Named; 4] = [
        Named::Folder,
        Named::Whole,
        Named::Unverified,
        Named::Incomplete,
    ];

    /// The name of a file of which @worst is known.
    pub(crate) fn of(worst: Option<DoubtKind>) -> Named {
        match worst {
            None => Named::Whole,
            Some(DoubtKind::Unverified) => Named::Unverified,
            Some(DoubtKind::Damaged | DoubtKind::Unread) => Named::Incomplete,
        }
    }

    /// Whether a file so named is given out though a doubt of @kind speaks against it.
    pub(crate) fn admits(self, kind: DoubtKind) -> bool {
        match self {
            Named::Folder | Named::Whole => false,
            Named::Unverified => kind == DoubtKind::Unverified,
            Named::Incomplete => true,
        }
    }

    /// Its word in an id.
    pub(crate) fn word(self) -> &'static str {
        match self {
            Named::Folder => "folder",
            Named::Whole => "whole",
            Named::Unverified => "unverified",
            Named::Incomplete => "incomplete",
        }
    }

    pub(crate) fn of_word(word: &str) -> Option<Named> {
        Named::ALL.into_iter().find(|n| n.word() == word)
    }

    /// What the document @name is called in the place.
    pub(crate) fn name(self, name: &str) -> String {
        match self {
            Named::Folder | Named::Whole => name.to_string(),
            Named::Incomplete => with_word(name, ".incomplete", ""),
            Named::Unverified => {
                let is_ending = |end: &str| (1..=ENDING_MAX).contains(&end.len());
                let (stem, ending) = match name.rsplit_once('.') {
                    Some((stem, end)) if !stem.is_empty() && is_ending(end) => {
                        (stem, &name[stem.len()..])
                    }
                    _ => (name, ""),
                };
                with_word(stem, ".unverified", ending)
            }
        }
    }
}

/// @stem, @word and @ending as one name, @stem cut where it would be too long.
fn with_word(stem: &str, word: &str, ending: &str) -> String {
    let mut end = stem.len().min(NAME_MAX - word.len() - ending.len());
    while !stem.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}{word}{ending}", &stem[..end])
}

/// What the reads through one handle got of a file called [`Named::Incomplete`].
#[derive(Debug)]
pub(crate) struct Rescued {
    size: u64,
    /// What spoke against the file at its open.
    doubted: Option<AppError>,
    /// The bytes that are gone without a trace of where ([`abfs_fs_read::Volume::missing`]); None: not known.
    gone: Option<u64>,
    /// What the reads gave as zeroes.
    pub(crate) gaps: Gaps,
    /// What was read at all.
    read: Ranges,
    /// What the list was told last.
    told: Option<Missing>,
}

impl Rescued {
    pub(crate) fn new(size: u64, doubted: Option<AppError>, gone: Option<u64>) -> Rescued {
        Rescued {
            size,
            doubted,
            gone,
            gaps: Gaps::default(),
            read: Ranges::default(),
            told: None,
        }
    }

    /// @len bytes from @offset on were given out.
    pub(crate) fn was_read(&mut self, offset: u64, len: usize) {
        self.read.add(offset..offset.saturating_add(len as u64));
    }

    /// None as long as nothing is missing and there is more to read.
    fn missing(&self) -> Option<Missing> {
        let Gaps { lost, unknown } = &self.gaps;
        let to_end = self.read.bytes() >= self.size;
        let zeroes = lost.bytes().saturating_add(unknown.bytes());
        let missing = Missing {
            bytes: zeroes.saturating_add(self.gone.unwrap_or(0)).min(self.size),
            more: !to_end || self.gone.is_none() || lost.more() || unknown.more(),
        };
        (missing.bytes > 0 || !missing.more).then_some(missing)
    }

    /// Why the file is in the list, if it is one for it.
    fn why(&self) -> Option<AppError> {
        let Gaps { lost, unknown } = &self.gaps;
        if lost.bytes() > 0 || self.gone.is_some_and(|gone| gone > 0) {
            return Some(AppError::new(Kind::Damaged, "a part of it is missing"));
        }
        let unread = || AppError::new(Kind::Unread, "a part of it could not be found");
        let doubted = self.doubted.clone();
        doubted.or_else(|| (unknown.bytes() > 0).then(unread))
    }

    /// What the list is to say of the file, if that is another thing than it was told before.
    pub(crate) fn news(&mut self) -> Option<(AppError, Missing)> {
        let missing = self.missing()?;
        if self.told == Some(missing) {
            return None;
        }
        self.told = Some(missing);
        Some((self.why()?, missing))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_says_what_is_known_of_the_file() {
        for (worst, name, is) in [
            (None, "photo.jpg", "photo.jpg"),
            (
                Some(DoubtKind::Unverified),
                "photo.jpg",
                "photo.unverified.jpg",
            ),
            (
                Some(DoubtKind::Unverified),
                "a.tar.gz",
                "a.tar.unverified.gz",
            ),
            (Some(DoubtKind::Unverified), "noext", "noext.unverified"),
            (Some(DoubtKind::Unverified), ".hidden", ".hidden.unverified"),
            (Some(DoubtKind::Unverified), "dot.", "dot..unverified"),
            (
                Some(DoubtKind::Damaged),
                "photo.jpg",
                "photo.jpg.incomplete",
            ),
            (Some(DoubtKind::Unread), "photo.jpg", "photo.jpg.incomplete"),
        ] {
            assert_eq!(Named::of(worst).name(name), is, "{worst:?}");
        }
        assert_eq!(Named::Folder.name("a.b"), "a.b");
    }

    #[test]
    fn a_long_name_keeps_the_word_and_its_ending() {
        for long in [
            "x".repeat(255),
            "\u{e4}".repeat(127),
            "\u{fffd}".repeat(255),
        ] {
            let name = Named::Incomplete.name(&long);
            assert!(name.len() <= NAME_MAX && name.len() > NAME_MAX - 3);
            let stem = name.strip_suffix(".incomplete").expect("the word");
            assert!(long.starts_with(stem));
        }
        let name = Named::Unverified.name(&format!("{}.jpg", "\u{e4}".repeat(125)));
        assert!(name.len() <= NAME_MAX && name.ends_with("\u{e4}.unverified.jpg"));
        let no_ending = Named::Unverified.name(&format!("a.{}", "x".repeat(250)));
        assert!(no_ending.len() == NAME_MAX && no_ending.ends_with("x.unverified"));
    }

    #[test]
    fn a_file_is_given_out_only_for_what_its_name_says() {
        use DoubtKind as D;
        for (named, admitted) in [
            (Named::Folder, &[][..]),
            (Named::Whole, &[]),
            (Named::Unverified, &[D::Unverified]),
            (Named::Incomplete, &[D::Unread, D::Unverified, D::Damaged]),
        ] {
            for kind in [D::Unread, D::Unverified, D::Damaged] {
                assert_eq!(
                    named.admits(kind),
                    admitted.contains(&kind),
                    "{named:?}, {kind:?}"
                );
            }
        }
    }

    /// What is told of a file of 100 bytes after each of @reads, a range and what of it is lost and unknown.
    fn told(
        doubted: Option<Kind>,
        gone: Option<u64>,
        reads: &[(std::ops::Range<u64>, u64, u64)],
    ) -> Vec<Option<(Kind, u64, bool)>> {
        let doubted = doubted.map(|kind| AppError::new(kind, "doubted"));
        let mut rescued = Rescued::new(100, doubted, gone);
        let reads = reads.iter().map(|(range, lost, unknown)| {
            rescued.was_read(range.start, (range.end - range.start) as usize);
            rescued.gaps.lost.add(range.start..range.start + lost);
            rescued.gaps.unknown.add(range.end - unknown..range.end);
            let news = rescued.news();
            news.map(|(e, missing)| (e.kind, missing.bytes, missing.more))
        });
        reads.collect()
    }

    #[test]
    fn what_is_missing_is_at_least_that_until_the_whole_file_was_read() {
        let damaged = Some(Kind::Damaged);
        // In any order, and a part twice.
        let reads = [
            (50..100, 10, 0),
            (50..100, 10, 0),
            (0..40, 0, 0),
            (40..50, 0, 5),
        ];
        let is = [
            Some((Kind::Damaged, 10, true)),
            None,
            None,
            Some((Kind::Damaged, 15, false)),
        ];
        assert_eq!(told(damaged, Some(0), &reads), is);
        // Gone without a trace, and never more than the file has.
        let is = [
            Some((Kind::Damaged, 100, true)),
            Some((Kind::Damaged, 100, false)),
        ];
        let reads = [(0..50, 0, 0), (50..100, 0, 0)];
        assert_eq!(told(damaged, Some(512), &reads), is);
        // Not all can be told, so never the whole number.
        let is = [Some((Kind::Unread, 100, true))];
        assert_eq!(told(None, None, &[(0..100, 0, 100)]), is);
    }

    #[test]
    fn a_file_read_whole_is_listed_only_if_something_spoke_against_it() {
        let all = [(0..100, 0, 0)];
        assert_eq!(told(None, Some(0), &all), [None]);
        let is = [Some((Kind::Unverified, 0, false))];
        assert_eq!(told(Some(Kind::Unverified), Some(0), &all), is);
        assert_eq!(told(Some(Kind::Damaged), Some(0), &[(0..99, 0, 0)]), [None]);
    }
}
