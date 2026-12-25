// SPDX-License-Identifier: GPL-2.0-only
//! The rescue place of a disk (docs/agents/plan-damage.md, D8): a second root in other apps with the files
//! that the normal one refuses. What a file is called there, how it is given out, and what one read of it
//! did not get. On only while the user has it on, for one open of a disk that is known to be damaged or
//! that could not be read whole.

use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, MutexGuard, PoisonError};

use abfs_fs_read::{Doubt, DoubtKind, Gaps, Ranges, SubvolInum};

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

/// Whether what @doubt is of cannot be verified, and that is all: the whole way to it was checked, so that nothing
/// is missing without a sign. The kind alone does not say it.
pub(crate) fn only_unverified(doubt: &Doubt) -> bool {
    doubt.kind == DoubtKind::Unverified && !doubt.unchecked
}

/// As what the place names a document. Its id says it too, so that a file is given out as it was named, whatever
/// was found since.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Named {
    Folder,
    /// Nothing is known to be wrong: its own name, and a read that fails is an error.
    Whole,
    /// `photo.unverified.jpg`: read as [`Named::Whole`]. Only a file of which nothing can be missing without a
    /// sign ([`only_unverified`]).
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
    pub(crate) fn of(worst: Option<&Doubt>) -> Named {
        match worst {
            None => Named::Whole,
            Some(doubt) if only_unverified(doubt) => Named::Unverified,
            Some(_) => Named::Incomplete,
        }
    }

    /// Whether a file so named is given out though @doubt speaks against it.
    pub(crate) fn admits(self, doubt: &Doubt) -> bool {
        match self {
            Named::Folder | Named::Whole => false,
            Named::Unverified => only_unverified(doubt),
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

    /// What the document @name is called in the place, with the inode's @number before the word if there is one.
    pub(crate) fn name(self, name: &str, number: Option<u64>) -> String {
        let number = number.map_or_else(String::new, |number| format!(".{number}"));
        match self {
            Named::Folder | Named::Whole => name.to_string(),
            Named::Incomplete => with_word(name, &format!("{number}.incomplete"), ""),
            Named::Unverified => {
                let is_ending = |end: &str| (1..=ENDING_MAX).contains(&end.len());
                let (stem, ending) = match name.rsplit_once('.') {
                    Some((stem, end)) if !stem.is_empty() && is_ending(end) => {
                        (stem, &name[stem.len()..])
                    }
                    _ => (name, ""),
                };
                with_word(stem, &format!("{number}.unverified"), ending)
            }
        }
    }
}

/// The files among @docs, all of one folder with their own names, that need their number in the name they get:
/// those that would be called as another one is, as an app that saves by name would write one over the other.
/// Those @numbered before have it already.
pub(crate) fn alike<'a>(
    docs: impl Iterator<Item = (SubvolInum, Named, &'a str)> + Clone,
    numbered: &HashSet<SubvolInum>,
) -> Vec<SubvolInum> {
    let name = |(inum, named, name): (SubvolInum, Named, &str)| {
        let number = numbered.contains(&inum).then_some(inum.inum);
        named.name(name, number)
    };
    let mut nr: HashMap<String, usize> = HashMap::new();
    for doc in docs.clone() {
        *nr.entry(name(doc)).or_default() += 1;
    }
    let has_word = |named| matches!(named, Named::Unverified | Named::Incomplete);
    docs.filter(|doc| has_word(doc.1) && nr[&name(*doc)] > 1)
        .map(|doc| doc.0)
        .collect()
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
    /// [`abfs_fs_read::Volume::errors`] just before the file was last judged.
    pub(crate) judged: u64,
    /// What spoke against the file then.
    doubted: Option<AppError>,
    /// Not all could be checked ([`Doubt::unchecked`]), then or before.
    unchecked: bool,
    /// The bytes that are gone without a trace of where ([`abfs_fs_read::Volume::missing`]), the most found so
    /// far; None: once it could not be told.
    gone: Option<u64>,
    /// That was another number when the file was judged again, so what was read before may miss more.
    changed: bool,
    /// What the reads gave as zeroes.
    pub(crate) gaps: Gaps,
    /// What was read at all.
    read: Ranges,
    /// What the list was told last.
    told: Option<Missing>,
}

impl Rescued {
    pub(crate) fn new(
        size: u64,
        judged: u64,
        doubted: Option<AppError>,
        gone: Option<u64>,
    ) -> Rescued {
        Rescued {
            size,
            judged,
            unchecked: doubted.as_ref().is_some_and(|e| e.unchecked),
            doubted,
            gone,
            changed: false,
            gaps: Gaps::default(),
            read: Ranges::default(),
            told: None,
        }
    }

    /// Whether the engine met no error since the file was last judged, @errors being what
    /// [`Rescued::judged`] is of now.
    pub(crate) fn is_judged(&self, errors: u64) -> bool {
        errors == self.judged
    }

    /// The file judged again, @errors being what [`Rescued::judged`] was before it: what was found counts
    /// also for what was read before.
    pub(crate) fn judged_again(
        &mut self,
        errors: u64,
        doubted: Option<AppError>,
        gone: Option<u64>,
    ) {
        self.judged = errors;
        self.unchecked |= doubted.as_ref().is_some_and(|e| e.unchecked);
        self.doubted = doubted.or(self.doubted.take());
        self.changed |= self.gone != gone;
        self.gone = self.gone.zip(gone).map(|(old, new)| old.max(new));
    }

    /// @len bytes from @offset on were given out.
    pub(crate) fn was_read(&mut self, offset: u64, len: usize) {
        self.read.add(offset..offset.saturating_add(len as u64));
    }

    /// None as long as nothing is known to be missing and there is more to read.
    fn missing(&self) -> Option<Missing> {
        let Gaps { lost, unknown } = &self.gaps;
        let whole = self.read.bytes() >= self.size;
        let zeroes = lost.bytes().saturating_add(unknown.bytes());
        let not_told = self.gone.is_none() || self.unchecked || self.changed;
        let missing = Missing {
            bytes: zeroes.saturating_add(self.gone.unwrap_or(0)).min(self.size),
            more: !whole || not_told || lost.more() || unknown.more(),
            whole,
        };
        (missing.bytes > 0 || whole).then_some(missing)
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
            let doubt = worst.map(|kind| Doubt::new(kind, "why"));
            assert_eq!(Named::of(doubt.as_ref()).name(name, None), is, "{worst:?}");
        }
        assert_eq!(Named::Folder.name("a.b", None), "a.b");
        assert_eq!(Named::of(Some(&unchecked())), Named::Incomplete);
    }

    /// It cannot be verified, and not all could be checked.
    fn unchecked() -> Doubt {
        Doubt {
            unchecked: true,
            ..Doubt::new(DoubtKind::Unverified, "why")
        }
    }

    #[test]
    fn files_that_would_be_called_the_same_have_their_number_in_their_name() {
        use Named::{Folder, Incomplete, Unverified, Whole};
        let long = ["a", "b"].map(|end| format!("{}{end}", "x".repeat(250)));
        let docs = [
            (1, Incomplete, "photo.jpg"),
            (2, Whole, "photo.jpg.incomplete"),
            (3, Incomplete, "other.jpg"),
            (4, Unverified, "a.jpg"),
            (5, Folder, "a.unverified.jpg"),
            (6, Incomplete, long[0].as_str()),
            (7, Incomplete, long[1].as_str()),
        ];
        let docs = docs.map(|(inum, named, name)| (SubvolInum { subvol: 1, inum }, named, name));
        let mut numbered = HashSet::new();
        let found = alike(docs.into_iter(), &numbered);
        let inums: Vec<u64> = found.iter().map(|i| i.inum).collect();
        assert_eq!(inums, [1, 4, 6, 7]);
        numbered.extend(found);
        assert_eq!(alike(docs.into_iter(), &numbered), [], "once is enough");
        let names = docs.map(|(inum, named, name)| {
            named.name(name, numbered.contains(&inum).then_some(inum.inum))
        });
        assert_eq!(names[0], "photo.jpg.1.incomplete");
        assert_eq!(names[3], "a.4.unverified.jpg");
        assert!(names[5].len() == NAME_MAX && names[5].ends_with("x.6.incomplete"));
        assert_eq!(names.iter().collect::<HashSet<_>>().len(), names.len());
    }

    #[test]
    fn a_long_name_keeps_the_word_and_its_ending() {
        for long in [
            "x".repeat(255),
            "\u{e4}".repeat(127),
            "\u{fffd}".repeat(255),
        ] {
            let name = Named::Incomplete.name(&long, None);
            assert!(name.len() <= NAME_MAX && name.len() > NAME_MAX - 3);
            let stem = name.strip_suffix(".incomplete").expect("the word");
            assert!(long.starts_with(stem));
        }
        let name = Named::Unverified.name(&format!("{}.jpg", "\u{e4}".repeat(125)), None);
        assert!(name.len() <= NAME_MAX && name.ends_with("\u{e4}.unverified.jpg"));
        let no_ending = Named::Unverified.name(&format!("a.{}", "x".repeat(250)), None);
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
                    named.admits(&Doubt::new(kind, "why")),
                    admitted.contains(&kind),
                    "{named:?}, {kind:?}"
                );
            }
            let any = named == Named::Incomplete;
            assert_eq!(named.admits(&unchecked()), any, "{named:?}, unchecked");
        }
    }

    /// What is told of a file of 100 bytes after each of @reads, a range and what of it is lost and unknown.
    fn told(
        doubted: Option<Kind>,
        gone: Option<u64>,
        reads: &[(std::ops::Range<u64>, u64, u64)],
    ) -> Vec<Option<(Kind, u64, bool)>> {
        let doubted = doubted.map(|kind| AppError::new(kind, "doubted"));
        let mut rescued = Rescued::new(100, 0, doubted, gone);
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

    #[test]
    fn what_is_found_while_a_file_is_read_counts_for_all_of_it() {
        let gone = |first, then: &[Option<u64>]| {
            let mut rescued = Rescued::new(100, 0, None, first);
            for (errors, gone) in then.iter().enumerate() {
                rescued.judged_again(errors as u64 + 1, None, *gone);
            }
            assert_eq!(rescued.judged, then.len() as u64);
            rescued.was_read(0, 100);
            rescued.news().map(|(_, m)| (m.bytes, m.more))
        };
        assert_eq!(gone(Some(8), &[Some(8)]), Some((8, false)), "the same");
        // What was read before may miss more than is known now: "at least", for good.
        for then in [&[Some(8)][..], &[Some(8), Some(8)]] {
            assert_eq!(gone(Some(0), then), Some((8, true)), "{then:?}");
        }
        assert_eq!(gone(Some(8), &[Some(4)]), Some((8, true)), "the larger");
        assert_eq!(gone(Some(8), &[None, Some(8)]), None, "never the whole");

        // Not all could be checked: never a whole number, whatever the sums say.
        let e = AppError::of_doubt(&unchecked(), "why");
        let mut rescued = Rescued::new(100, 0, None, Some(0));
        rescued.gaps.lost.add(0..10);
        rescued.judged_again(1, Some(e), Some(0));
        let damaged = AppError::new(Kind::Damaged, "why");
        rescued.judged_again(2, Some(damaged), Some(0));
        rescued.was_read(0, 100);
        let (_, missing) = rescued.news().expect("a number");
        assert_eq!((missing.bytes, missing.more), (10, true));
    }

    #[test]
    fn an_error_met_since_has_the_file_judged_again() {
        let mut rescued = Rescued::new(100, 3, None, Some(0));
        assert!(rescued.is_judged(3));
        assert!(!rescued.is_judged(4), "one more since then");
        rescued.judged_again(4, None, Some(0));
        assert!(rescued.is_judged(4) && !rescued.is_judged(5));
    }

    #[test]
    fn more_gaps_than_are_kept_make_the_number_at_least() {
        const SIZE: u64 = 1 << 20;
        for (is_lost, kind) in [(true, Kind::Damaged), (false, Kind::Unread)] {
            let mut rescued = Rescued::new(SIZE, 0, None, Some(0));
            let Gaps { lost, unknown } = &mut rescued.gaps;
            let gaps = if is_lost { lost } else { unknown };
            // Each a byte, with one between them.
            for at in (0..SIZE).step_by(2) {
                gaps.add(at..at + 1);
            }
            assert!(gaps.more(), "not enough gaps for this test");
            let bytes = gaps.bytes();
            rescued.was_read(0, SIZE as usize);
            let (e, missing) = rescued.news().expect("a number");
            assert_eq!(e.kind, kind);
            let is = Missing {
                bytes,
                more: true,
                whole: true,
            };
            assert_eq!(missing, is);
        }
    }

    #[test]
    fn a_file_not_all_checked_and_read_whole_is_told_with_no_number() {
        let e = AppError::of_doubt(&unchecked(), "why");
        let mut rescued = Rescued::new(100, 0, Some(e), Some(0));
        rescued.was_read(0, 60);
        assert_eq!(rescued.news(), None, "not yet");
        rescued.was_read(60, 40);
        let (e, missing) = rescued.news().expect("news");
        assert_eq!(e.kind, Kind::Unverified);
        let is = Missing {
            bytes: 0,
            more: true,
            whole: true,
        };
        assert_eq!(missing, is);
        assert_eq!(rescued.news(), None, "once");
    }
}
