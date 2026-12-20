// SPDX-License-Identifier: GPL-2.0-only
use super::*;

const MIB: u64 = MAX_IO_SIZE as u64;

fn plan(offset: u64, end: u64, block: u64) -> Vec<Piece> {
    pieces(offset, end, block).collect()
}

/// The pieces of @offset..@end cover it exactly, in order, each a whole number of blocks from a
/// block boundary and at most `MAX_IO_SIZE`.
fn check_cover(offset: u64, end: u64, block: u64) {
    let mut pos = offset;
    for p in plan(offset, end, block) {
        assert_eq!(p.start % block, 0, "{p:?}");
        assert_eq!(p.len as u64 % block, 0, "{p:?}");
        assert!(p.len <= MAX_IO_SIZE, "{p:?}");
        assert!(p.take > 0 && p.skip + p.take <= p.len, "{p:?}");
        assert_eq!(p.start + p.skip as u64, pos, "{p:?}");
        pos += p.take as u64;
    }
    assert_eq!(pos, end.max(offset), "{offset}..{end} at blocks of {block}");
}

#[test]
fn an_aligned_read_is_one_piece_of_whole_blocks() {
    assert_eq!(
        plan(4096, 4096 + 100, 4096),
        [Piece {
            start: 4096,
            len: 4096,
            skip: 0,
            take: 100
        }]
    );
}

#[test]
fn an_unaligned_read_starts_on_the_block_before_it() {
    assert_eq!(
        plan(1000, 1100, 512),
        [Piece {
            start: 512,
            len: 1024,
            skip: 488,
            take: 100
        }]
    );
}

#[test]
fn a_read_over_the_largest_io_is_split() {
    assert_eq!(
        plan(3, 2 * MIB + 5, 4096),
        [
            Piece {
                start: 0,
                len: MAX_IO_SIZE,
                skip: 3,
                take: MAX_IO_SIZE - 3
            },
            Piece {
                start: MIB,
                len: MAX_IO_SIZE,
                skip: 0,
                take: MAX_IO_SIZE
            },
            Piece {
                start: 2 * MIB,
                len: 4096,
                skip: 0,
                take: 5
            },
        ]
    );
}

#[test]
fn an_empty_range_reads_nothing() {
    assert_eq!(plan(10, 10, 512), []);
    assert_eq!(plan(10, 5, 512), []);
}

#[test]
fn pieces_cover_any_range() {
    for block in [512, 4096, 65536] {
        for offset in [0, 1, 511, 512, 4095, MIB - 1, MIB, MIB + 1] {
            for len in [0, 1, 511, 4096, MIB - 1, MIB, MIB + 1, 3 * MIB + 7] {
                check_cover(offset, offset + len, block);
            }
        }
    }
}

#[test]
fn no_source_is_named_as_such() {
    let err = open_engine(&[], None)
        .err()
        .expect("an empty list opens nothing");
    assert_eq!(err.to_string(), "no block source to open");
    assert!(err.engine_error().is_none());
}

#[test]
fn a_path_with_a_nul_is_refused_before_the_engine() {
    let err = open_engine_path(Path::new("a\0b"), None)
        .err()
        .expect("a NUL in a path opens nothing");
    assert_eq!(err.to_string(), "a\0b: the path has a NUL");
}
