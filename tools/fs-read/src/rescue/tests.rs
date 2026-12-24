// SPDX-License-Identifier: GPL-2.0-only
use super::*;
use bcachefs_kernel::os::block_source::SourceError;

const BLOCK: u64 = 512;

fn part(at: Range<u64>, how: How) -> Part {
    Part { at, how }
}

/// The error of a read that failed for @cause with the engine's error @engine; the device said so, if it was
/// the reason.
fn error(cause: Cause, engine: Option<Errcode>) -> Error {
    let device = (cause != Cause::Damaged).then_some((cause, SourceError::Timeout));
    let e = match engine {
        Some(code) => Error::engine("a read", code.into()),
        None => Error::new("a read"),
    };
    e.met(cause == Cause::Damaged, device)
}

fn ranges(of: impl IntoIterator<Item = (u64, u64)>) -> Ranges {
    let mut ranges = Ranges::default();
    of.into_iter()
        .for_each(|(start, end)| ranges.add(start..end));
    ranges
}

/// A file whose byte at each offset is known, never 0.
fn byte(at: u64) -> u8 {
    (at % 251) as u8 + 1
}

/// A file of @parts in which what has a byte of @bad cannot be read, and what the reads asked for.
struct File {
    parts: Vec<Part>,
    bad: Vec<u64>,
    cause: Cause,
    asked: Vec<Range<u64>>,
}

impl File {
    fn new(parts: Vec<Part>, bad: &[u64]) -> File {
        File {
            parts,
            bad: bad.to_vec(),
            cause: Cause::Damaged,
            asked: Vec::new(),
        }
    }

    /// As the engine reads: whole blocks, and all of a part that is had whole or not at all.
    fn read(&mut self, want: Range<u64>, into: &mut [u8]) -> Result<()> {
        assert!(!want.is_empty() && (want.end - want.start) as usize == into.len());
        self.asked.push(want.clone());
        let blocks = want.start / BLOCK * BLOCK..want.end.next_multiple_of(BLOCK);
        let fails = |at: &u64| {
            let part = self.parts.iter().find(|p| p.at.contains(at)).unwrap();
            let met = part.at.start < blocks.end && blocks.start < part.at.end;
            blocks.contains(at) || (part.how == How::Whole && met)
        };
        if self.bad.iter().any(fails) {
            return Err(error(self.cause, Some(Errcode::data_read)));
        }
        for (at, b) in want.zip(into) {
            *b = byte(at);
        }
        Ok(())
    }

    /// The bytes @wanted, with the gaps in @gaps; what was in the caller's buffer before is not 0.
    fn rescue(&mut self, wanted: Range<u64>, gaps: &mut Gaps) -> Result<Vec<u8>> {
        let mut out = vec![0xee; (wanted.end - wanted.start) as usize];
        let parts = self.parts.clone();
        fill(&parts, wanted, BLOCK, &mut out, gaps, |want, into| {
            self.read(want, into)
        })?;
        Ok(out)
    }

    /// The bytes @wanted read whole have exactly the gaps @lost and @unknown and are right elsewhere.
    fn check(&mut self, wanted: Range<u64>, lost: &[(u64, u64)], unknown: &[(u64, u64)]) {
        let mut gaps = Gaps::default();
        let out = self.rescue(wanted.clone(), &mut gaps).unwrap();
        assert_eq!(gaps.lost, ranges(lost.iter().copied()), "{wanted:?}");
        assert_eq!(gaps.unknown, ranges(unknown.iter().copied()), "{wanted:?}");
        let zeroed = |at| {
            let mut all = lost.iter().chain(unknown);
            all.any(|&(start, end)| (start..end).contains(&at))
        };
        for (at, b) in wanted.zip(out) {
            assert_eq!(b, if zeroed(at) { 0 } else { byte(at) }, "at {at}");
        }
    }
}

#[test]
fn ranges_are_sorted_joined_and_counted_once() {
    let r = ranges([(10, 20), (40, 50), (0, 5), (30, 30)]);
    assert_eq!(r.as_slice(), [0..5, 10..20, 40..50]);
    assert_eq!((r.bytes(), r.more()), (25, false));
    // Again, inside, touching, and over several.
    assert_eq!(ranges([(10, 20), (10, 20), (12, 15)]).bytes(), 10);
    assert_eq!(ranges([(10, 20), (20, 30), (5, 10)]), ranges([(5, 30)]));
    assert_eq!(
        ranges([(10, 20), (30, 40), (50, 60), (15, 55)]),
        ranges([(10, 60)])
    );
    assert_eq!(ranges([]).bytes(), 0);
}

#[test]
fn ranges_do_not_grow_without_an_end() {
    let max = RANGES_MAX as u64;
    let mut r = ranges((0..max).map(|n| (n * 4, n * 4 + 2)));
    assert_eq!((r.as_slice().len(), r.more()), (RANGES_MAX, false));
    r.add(max * 4..max * 4 + 2);
    assert_eq!((r.bytes(), r.more()), (max * 2, true));
    // What touches one that is kept still counts.
    r.add(2..3);
    assert_eq!((r.as_slice().len(), r.bytes()), (RANGES_MAX, max * 2 + 1));
    let mut other = Ranges::default();
    other.extend(r);
    assert!(other.more());
}

#[test]
fn gaps_of_several_reads_are_added_up() {
    let mut gaps = Gaps::default();
    assert!(gaps.is_empty());
    for (start, end) in [(0, 10), (5, 15)] {
        gaps.extend(Gaps {
            lost: ranges([(start, end)]),
            unknown: ranges([(100 + start, 100 + end)]),
        });
    }
    assert!(!gaps.is_empty());
    assert_eq!((gaps.lost.bytes(), gaps.unknown.bytes()), (15, 15));
}

#[test]
fn parts_cover_a_range_once() {
    let covered = cover(
        10..100,
        [
            part(0..20, How::Blocks),
            part(15..30, How::Lost),
            part(18..25, How::Blocks),
            part(40..50, How::Unknown),
            part(90..120, How::Blocks),
        ],
        How::Whole,
    );
    assert_eq!(
        covered,
        [
            part(10..20, How::Blocks),
            part(20..30, How::Lost),
            part(30..40, How::Whole),
            part(40..50, How::Unknown),
            part(50..90, How::Whole),
            part(90..100, How::Blocks),
        ]
    );
    assert_eq!(cover(5..9, [], How::Lost), [part(5..9, How::Lost)]);
    assert!(cover(5..5, [part(0..9, How::Blocks)], How::Lost).is_empty());
}

#[test]
fn each_part_of_a_sound_file_is_read_once() {
    let mut file = File::new(
        vec![part(0..2048, How::Whole), part(2048..8192, How::Blocks)],
        &[],
    );
    file.check(100..8000, &[], &[]);
    assert_eq!(file.asked, [100..2048, 2048..8000]);
}

#[test]
fn only_the_blocks_that_fail_are_zeroes() {
    let all = || vec![part(0..8192, How::Blocks)];
    for (bad, lost) in [
        (vec![4096], vec![(4096, 4608)]),
        (vec![0], vec![(0, 512)]),
        (vec![8191], vec![(7680, 8192)]),
        (vec![600, 7000], vec![(512, 1024), (6656, 7168)]),
        (vec![600, 1024], vec![(512, 1536)]),
    ] {
        File::new(all(), &bad).check(0..8192, &lost, &[]);
    }
    // The end of the file is in the middle of a block.
    File::new(all(), &[8000]).check(0..7900, &[(7680, 7900)], &[]);
}

#[test]
fn what_one_checksum_covers_is_lost_as_a_whole() {
    let parts = vec![
        part(0..2048, How::Whole),
        part(2048..4096, How::Whole),
        part(4096..8192, How::Blocks),
    ];
    let mut file = File::new(parts, &[3000, 5000]);
    file.check(0..8192, &[(2048, 4096), (4608, 5120)], &[]);
    // Each part of it fails alike, also one without the bad byte, and it is not asked twice.
    file.asked.clear();
    file.check(2100..2200, &[(2100, 2200)], &[]);
    assert_eq!(file.asked.len(), 1);
}

#[test]
fn what_the_index_does_not_have_is_never_asked_for() {
    let parts = vec![
        part(0..1024, How::Whole),
        part(1024..2048, How::Lost),
        part(2048..3072, How::Unknown),
        part(3072..4096, How::Blocks),
    ];
    let mut file = File::new(parts, &[]);
    file.check(500..4000, &[(1024, 2048)], &[(2048, 3072)]);
    assert_eq!(file.asked, [500..1024, 3072..4000]);
}

#[test]
fn the_answer_does_not_depend_on_how_it_is_cut() {
    let parts = vec![
        part(0..1536, How::Blocks),
        part(1536..4096, How::Whole),
        part(4096..5120, How::Lost),
        part(5120..6144, How::Unknown),
        part(6144..10240, How::Blocks),
    ];
    let mut file = File::new(parts, &[700, 1600, 9000]);
    let (size, mut whole_gaps) = (10000, Gaps::default());
    let whole = file.rescue(0..size, &mut whole_gaps).unwrap();
    for step in [1, 7, 511, 512, 513, 3000] {
        let (mut read, mut gaps) = (vec![0xee; size as usize], Gaps::default());
        // From the end to the start, each read twice.
        for start in (0..size).step_by(step).collect::<Vec<_>>().iter().rev() {
            let wanted = *start..(start + step as u64).min(size);
            for _ in 0..2 {
                let got = file.rescue(wanted.clone(), &mut gaps).unwrap();
                read[wanted.start as usize..wanted.end as usize].copy_from_slice(&got);
            }
        }
        assert!(read == whole, "reads of {step} bytes");
        assert_eq!(gaps, whole_gaps, "reads of {step} bytes");
    }
}

#[test]
fn a_failure_that_is_no_loss_is_an_error() {
    for cause in [Cause::Gone, Cause::Other] {
        let mut file = File::new(vec![part(0..8192, How::Blocks)], &[5000]);
        file.cause = cause;
        let failed = file.rescue(0..8192, &mut Gaps::default());
        assert_eq!(failed.unwrap_err().cause(), cause);
        assert_eq!(file.asked.len(), 1);
    }
}

#[test]
fn a_device_that_goes_away_in_the_second_try_is_an_error() {
    let mut turns = 0;
    let mut out = [0; 2048];
    let filled = fill(
        &[part(0..2048, How::Blocks)],
        0..2048,
        BLOCK,
        &mut out,
        &mut Gaps::default(),
        |_, _| {
            turns += 1;
            let cause = if turns < 4 {
                Cause::Medium
            } else {
                Cause::Gone
            };
            Err(error(cause, Some(Errcode::data_read)))
        },
    );
    assert_eq!(filled.unwrap_err().cause(), Cause::Gone);
    assert_eq!(turns, 4);
}

#[test]
fn what_is_right_when_read_again_is_no_gap() {
    let (mut turns, mut out, mut gaps) = (0, [0; 2048], Gaps::default());
    let parts = [part(0..1024, How::Whole), part(1024..2048, How::Blocks)];
    let filled = fill(&parts, 0..2048, BLOCK, &mut out, &mut gaps, |_, into| {
        turns += 1;
        if turns == 1 {
            return Err(error(Cause::Medium, Some(Errcode::data_read)));
        }
        into.fill(7);
        Ok(())
    });
    assert!(filled.is_ok() && gaps.is_empty() && out == [7; 2048]);
    assert_eq!(turns, 3);
}

#[test]
fn a_loss_is_what_the_engine_and_the_device_both_know() {
    use Errcode as E;
    for (cause, engine, is) in [
        (
            Cause::Damaged,
            Some(E::data_read_csum_err),
            Some(Lost::Damaged),
        ),
        (
            Cause::Damaged,
            Some(E::data_read_io_err),
            Some(Lost::Damaged),
        ),
        (
            Cause::Damaged,
            Some(E::extent_poisoned),
            Some(Lost::Damaged),
        ),
        (Cause::Damaged, Some(E::key_type_error), Some(Lost::Damaged)),
        (Cause::Damaged, Some(E::btree_node_read_err), None),
        (Cause::Medium, Some(E::data_read_io_err), Some(Lost::Medium)),
        (Cause::Medium, Some(E::btree_node_read_err), None),
        (Cause::Medium, Some(E::missing_indirect_extent), None),
        (Cause::Medium, None, None),
        (Cause::Other, Some(E::data_read_io_err), None),
        (Cause::Gone, Some(E::data_read_io_err), None),
    ] {
        let said = lost(Err(error(cause, engine))).ok();
        assert_eq!(said, is, "{cause:?} {engine:?}");
    }
    assert_eq!(lost(Ok(())).ok(), Some(Lost::Nothing));
}

#[test]
fn wrong_data_does_not_hide_what_the_device_said() {
    for (cause, is) in [
        (Cause::Medium, Some(Lost::Damaged)),
        (Cause::Gone, None),
        (Cause::Other, None),
    ] {
        let e = Error::engine("a read", Errcode::data_read_csum_err.into());
        let e = e.met(true, Some((cause, SourceError::Timeout)));
        assert_eq!(e.cause(), Cause::Damaged);
        assert_eq!(lost(Err(e)).ok(), is, "{cause:?}");
    }
}

#[test]
fn a_bad_sector_is_read_twice_however_long_the_call_is() {
    let parts = || {
        vec![
            part(0..2048, How::Whole),
            part(2048..4096, How::Whole),
            part(4096..8192, How::Blocks),
        ]
    };
    for (bad, near) in [(2100, 2100..2101), (5000, 5000..5001)] {
        for wanted in [near, 0..8192] {
            let mut file = File::new(parts(), &[bad]);
            file.cause = Cause::Medium;
            let mut gaps = Gaps::default();
            file.rescue(wanted.clone(), &mut gaps).unwrap();
            assert!(!gaps.is_empty());
            let over = file.asked.iter().filter(|asked| asked.contains(&bad));
            assert_eq!(over.count(), 2, "{bad} in {wanted:?}");
        }
    }
}

#[test]
fn units_are_a_whole_part_or_its_blocks() {
    let all = |want, how| units(&want, how, BLOCK).collect::<Vec<_>>();
    assert_eq!(all(100..5000, How::Whole).len(), 1);
    assert_eq!(
        all(100..1500, How::Blocks),
        [100..512, 512..1024, 1024..1500]
    );
    assert_eq!(all(600..700, How::Blocks).len(), 1);
    assert_eq!(all(u64::MAX - 5..u64::MAX, How::Blocks).len(), 1);
}

#[test]
fn an_index_is_lost_only_on_a_bad_medium_or_as_wrong_bytes() {
    assert!(is_lost_for(None) && is_lost_for(Some(Cause::Medium)));
    assert!(!is_lost_for(Some(Cause::Gone)) && !is_lost_for(Some(Cause::Other)));
}

#[test]
fn after_a_bad_node_the_walk_goes_on_where_the_next_begins() {
    let end = spos(7, 100, 5);
    // The search for offset 99 is for (100, snapshot): in this node, or already past it.
    assert_eq!(unknown_to(end, 7, 5, 1000), 100);
    assert_eq!(unknown_to(end, 7, 4, 1000), 100);
    assert_eq!(unknown_to(end, 7, 6, 1000), 99);
    assert_eq!(unknown_to(end, 6, 6, 1000), 1000);
}
