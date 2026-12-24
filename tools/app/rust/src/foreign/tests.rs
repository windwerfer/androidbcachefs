// SPDX-License-Identifier: GPL-2.0-only
//! Disks made here byte by byte, each only with the marks its case names.

use super::*;

const DISK_BYTES: u64 = 1 << 30;

fn blank() -> Start {
    Start::blank(DISK_BYTES)
}

/// A disk with each of @parts at its place.
fn disk(parts: &[(usize, &[u8])]) -> Start {
    let mut start = blank();
    put(&mut start, parts);
    start
}

fn put(start: &mut Start, parts: &[(usize, &[u8])]) {
    for (at, part) in parts {
        start.bytes[*at..at + part.len()].copy_from_slice(part);
    }
}

const BOOT: (usize, &[u8]) = (510, &[0x55, 0xaa]);

/// An MBR's entry number @i: of type @kind, from sector @first, @sectors long.
fn entry(start: &mut Start, i: usize, kind: u8, first: u32, sectors: u32) {
    let at = 446 + 16 * i;
    put(
        start,
        &[
            BOOT,
            (at + 4, &[kind]),
            (at + 8, &first.to_le_bytes()),
            (at + 12, &sectors.to_le_bytes()),
        ],
    );
}

fn ntfs() -> Start {
    disk(&[(3, b"NTFS    "), (11, &[0, 2, 8]), BOOT])
}

fn exfat() -> Start {
    disk(&[(3, b"EXFAT   "), (108, &[9, 3, 1]), BOOT])
}

/// 512 bytes a sector, 8 sectors a cluster, 32 reserved, 2 tables, a hard disk.
fn fat() -> Start {
    disk(&[
        (3, b"mkfs.fat"),
        (11, &[0, 2, 8, 32, 0, 2]),
        (21, &[0xf8]),
        (82, b"FAT32   "),
        BOOT,
    ])
}

fn bitlocker_to_go(id: usize) -> Start {
    let mut start = fat();
    put(&mut start, &[(3, b"MSWIN4.1"), (424, &BITLOCKER_IDS[id])]);
    start
}

fn luks(version: u8) -> Start {
    disk(&[(0, b"LUKS\xba\xbe"), (6, &[0, version])])
}

fn xfs() -> Start {
    disk(&[(0, b"XFSB")])
}

fn apfs() -> Start {
    disk(&[(32, b"NXSB"), (36, &4096u32.to_le_bytes())])
}

const HFS_PLUS: (usize, &[u8]) = (1024, b"H+\x00\x04");
const F2FS: (usize, &[u8]) = (1024, &[0x10, 0x20, 0xf5, 0xf2]);
/// Blocks of 4096 bytes, 32768 of them and 8192 inodes a group.
const EXT: [(usize, &[u8]); 4] = [
    (1048, &[2]),
    (1056, &[0, 0x80]),
    (1064, &[0, 0x20]),
    (1080, &[0x53, 0xef]),
];

fn btrfs() -> Start {
    let mut start = blank();
    start.btrfs[64..72].copy_from_slice(b"_BHRfS_M");
    start
}

fn mbr() -> Start {
    let mut start = blank();
    entry(&mut start, 0, 0x83, 2048, 100_000);
    start
}

/// A GPT on a disk of @sector bytes a sector.
fn gpt(sector: usize) -> Start {
    let mut start = blank();
    entry(&mut start, 0, PROTECTIVE, 1, u32::MAX);
    put(&mut start, &[(sector, b"EFI PART")]);
    start
}

/// @start with @change made to it.
fn with(mut start: Start, change: impl FnOnce(&mut Start)) -> Start {
    change(&mut start);
    start
}

#[test]
fn each_filesystem_and_table_is_known_by_its_marks() {
    let mut to_fvefs = ntfs();
    put(&mut to_fvefs, &[(3, b"-FVE-FS-")]);
    for (start, is) in [
        (ntfs(), Foreign::Ntfs),
        // Its mark at the end is not needed (Linux's ntfs3).
        (with(ntfs(), |s| s.bytes[510] = 0), Foreign::Ntfs),
        (exfat(), Foreign::ExFat),
        (fat(), Foreign::Fat),
        (with(fat(), |s| s.bytes[82] = 0), Foreign::Fat),
        (with(fat(), |s| s.bytes[510] = 0), Foreign::Fat),
        (with(fat(), |s| s.bytes[21] = 0xf0), Foreign::Fat),
        (to_fvefs, Foreign::BitLocker),
        (bitlocker_to_go(0), Foreign::BitLocker),
        (bitlocker_to_go(1), Foreign::BitLocker),
        (
            with(bitlocker_to_go(0), |s| s.bytes[3] = b'm'),
            Foreign::Fat,
        ),
        (luks(1), Foreign::Luks),
        (luks(2), Foreign::Luks),
        (xfs(), Foreign::Xfs),
        (apfs(), Foreign::Apfs),
        (disk(&[HFS_PLUS]), Foreign::HfsPlus),
        (disk(&[(1024, b"HX\x00\x05")]), Foreign::HfsPlus),
        (disk(&EXT), Foreign::Ext),
        (disk(&[F2FS]), Foreign::F2fs),
        (btrfs(), Foreign::Btrfs),
        (mbr(), Foreign::Mbr),
        // As `isohybrid` writes it: from sector 0 on.
        (with(blank(), |s| entry(s, 0, 0x17, 0, 9)), Foreign::Mbr),
        (gpt(512), Foreign::Gpt),
        (gpt(4096), Foreign::Gpt),
    ] {
        assert_eq!(start.marks(), [is]);
        assert!(!start.is_bcachefs(), "{is:?}");
    }
}

#[test]
fn half_a_mark_is_none() {
    for (what, start) in [
        ("nothing", blank()),
        ("only 55 aa", disk(&[BOOT])),
        (
            "NTFS, 3 bytes a sector",
            with(ntfs(), |s| put(s, &[(11, &[3, 0])])),
        ),
        ("exFAT, a FAT's numbers", with(exfat(), |s| s.bytes[63] = 1)),
        ("exFAT without 55 aa", with(exfat(), |s| s.bytes[511] = 0)),
        ("FAT, no table", with(fat(), |s| s.bytes[16] = 0)),
        ("FAT, nothing reserved", with(fat(), |s| s.bytes[14] = 0)),
        ("FAT, 3 sectors a cluster", with(fat(), |s| s.bytes[13] = 3)),
        ("FAT, no medium", with(fat(), |s| s.bytes[21] = 0xf1)),
        ("FAT, 0 bytes a sector", with(fat(), |s| s.bytes[12] = 0)),
        (
            "FAT without name or 55 aa",
            with(fat(), |s| put(s, &[(82, &[0]), (510, &[0])])),
        ),
        (
            "HPFS with FAT's numbers",
            with(fat(), |s| put(s, &[(82, &[0]), (54, b"HPFS    ")])),
        ),
        (
            "JFS with FAT's numbers",
            with(fat(), |s| put(s, &[(82, &[0]), (54, b"JFS     ")])),
        ),
        ("LUKS 3", luks(3)),
        ("APFS, blocks of 0", with(apfs(), |s| s.bytes[37] = 0)),
        ("APFS, huge blocks", with(apfs(), |s| s.bytes[39] = 1)),
        ("HFS+ 3", disk(&[(1024, b"H+\x00\x03")])),
        ("ext, only its mark", disk(&EXT[3..])),
        (
            "ext, no blocks a group",
            with(disk(&EXT), |s| s.bytes[1057] = 0),
        ),
        (
            "ext, no inodes a group",
            with(disk(&EXT), |s| s.bytes[1065] = 0),
        ),
        ("ext, huge blocks", with(disk(&EXT), |s| s.bytes[1048] = 7)),
        ("a GPT's header alone", disk(&[(512, b"EFI PART"), BOOT])),
        (
            "the same, sectors of 4096",
            disk(&[(4096, b"EFI PART"), BOOT]),
        ),
        ("MBR without 55 aa", with(mbr(), |s| s.bytes[510] = 0)),
        (
            "text where the table is",
            with(mbr(), |s| s.bytes[478] = b'D'),
        ),
        ("MBR, type 0", with(blank(), |s| entry(s, 0, 0, 2048, 9))),
        (
            "MBR, no sectors",
            with(blank(), |s| entry(s, 0, 7, 2048, 0)),
        ),
        (
            "MBR, begins after the disk",
            with(blank(), |s| entry(s, 0, 7, u32::MAX, 9)),
        ),
    ] {
        assert_eq!(start.marks(), [], "{what}");
    }
}

/// The disk @later has got since what it has from @earlier: what of @earlier is not zero stays, but where
/// @later writes, which is all of the first sector up to @boot_code if that is kept, or whole.
fn over(earlier: &Start, later: &Start, boot_code_kept: bool) -> Start {
    let mut start = blank();
    start.bytes.clone_from(&earlier.bytes);
    start.btrfs.clone_from(&earlier.btrfs);
    let from = if boot_code_kept { 440 } else { 0 };
    start.bytes[from..512].copy_from_slice(&later.bytes[from..512]);
    for (at, byte) in later.bytes.iter().enumerate().skip(512) {
        if *byte != 0 {
            start.bytes[at] = *byte;
        }
    }
    start
}

#[test]
fn a_boot_sectors_end_is_no_partition_table_and_a_gpt_is_no_mbr() {
    // `mkfs.fat --mbr`: an entry from sector 0 on.
    let fake = with(fat(), |s| entry(s, 0, 0x0c, 0, 100_000));
    assert_eq!(fake.marks(), [Foreign::Fat]);
    // Where BitLocker To Go has its metadata: numbers that are a partition by an MBR's rules.
    let mut to_go = bitlocker_to_go(0);
    to_go.size = 64 << 30;
    for (at, metadata) in [
        (440, 0x0211_0200u64),
        (448, 0x0291_0200),
        (456, 0x0311_0200),
    ] {
        put(&mut to_go, &[(at, &metadata.to_le_bytes())]);
    }
    assert_eq!(to_go.partitions(), [0x91]);
    assert_eq!(to_go.marks(), [Foreign::BitLocker]);
    // A GPT whose header is not there, and one beside partitions for old systems.
    let bare = with(gpt(512), |s| s.bytes[512] = 0);
    assert_eq!(bare.marks(), [Foreign::Gpt]);
    let hybrid = with(gpt(512), |s| entry(s, 1, 7, 2048, 9));
    assert_eq!(hybrid.marks(), [Foreign::Gpt]);
}

#[test]
fn what_is_older_than_the_table_is_not_named() {
    for earlier in [
        ntfs(),
        exfat(),
        fat(),
        bitlocker_to_go(0),
        luks(1),
        xfs(),
        apfs(),
    ] {
        for sector in [512, 4096] {
            let start = over(&earlier, &gpt(sector), true);
            let was = earlier.marks();
            assert_eq!(
                start.marks(),
                [Foreign::Gpt],
                "{was:?}, sectors of {sector}"
            );
        }
    }
    for earlier in [luks(2), xfs(), apfs()] {
        let start = over(&earlier, &mbr(), true);
        assert_eq!(start.marks(), [Foreign::Mbr], "{:?}", earlier.marks());
    }
    // The formatter wrote the first sector, the GPT's header stayed.
    for later in [ntfs(), fat(), luks(1), xfs()] {
        let start = over(&gpt(4096), &later, false);
        assert_eq!(start.marks(), later.marks());
    }
}

#[test]
fn where_the_bytes_cannot_tell_all_are_named() {
    let start = over(&ntfs(), &mbr(), true);
    assert_eq!(start.marks(), [Foreign::Ntfs, Foreign::Mbr]);
    // Of a GPT whose header is not there.
    let start = over(&fat(), &with(gpt(512), |s| s.bytes[512] = 0), true);
    assert_eq!(start.marks(), [Foreign::Fat, Foreign::Gpt]);
    let start = over(&disk(&EXT), &mbr(), false);
    assert_eq!(start.marks(), [Foreign::Mbr, Foreign::Ext]);
    let start = over(&btrfs(), &exfat(), false);
    assert_eq!(start.marks(), [Foreign::ExFat, Foreign::Btrfs]);
}

#[test]
fn a_superblock_of_bcachefs_is_known_by_either_mark() {
    for at in [3584, 4120] {
        for magic in [BCHFS_MAGIC, BCACHE_MAGIC] {
            assert!(disk(&[(at, &magic)]).is_bcachefs());
            assert!(!disk(&[(at + 1, &magic)]).is_bcachefs());
        }
    }
}

#[test]
fn a_layouts_mark_beside_a_newer_table_is_of_an_earlier_bcachefs() {
    let layout: (usize, &[u8]) = (3584, &BCHFS_MAGIC);
    for table in [mbr(), gpt(512)] {
        let mut start = with(table, |s| put(s, &[layout]));
        assert!(!start.is_bcachefs() && start.has_layout());
        put(&mut start, &[(4120, &BCHFS_MAGIC)]);
        assert!(start.is_bcachefs(), "the superblock's own mark");
    }
    // Not a table: only the end of a boot sector.
    assert!(disk(&[layout, BOOT]).is_bcachefs());
}

#[test]
fn no_bytes_make_it_panic() {
    // xorshift64: the same bytes in every run.
    let mut state = 0x9e37_79b9_7f4a_7c15u64;
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    let made = [
        ntfs,
        exfat,
        fat,
        xfs,
        apfs,
        btrfs,
        mbr,
        || luks(1),
        || gpt(512),
        || disk(&EXT),
    ];
    for round in 0..20_000 {
        let mut start = made[round % made.len()]();
        start.size = next() >> (next() % 64);
        for _ in 0..1 + round % 40 {
            // Mostly where the marks are.
            let at = [512, 1100, START_BYTES][round % 3];
            start.bytes[next() as usize % at] = next() as u8;
        }
        text(&start.marks(), start.has_layout());
        start.is_bcachefs();
    }
    let ones = Start {
        size: u64::MAX,
        bytes: vec![0xff; START_BYTES],
        btrfs: vec![0xff; BTRFS_BYTES],
    };
    assert_eq!(ones.marks(), []);
}

const ALL: [Foreign; 13] = [
    Foreign::Gpt,
    Foreign::Mbr,
    Foreign::BitLocker,
    Foreign::Ntfs,
    Foreign::ExFat,
    Foreign::Fat,
    Foreign::Luks,
    Foreign::Xfs,
    Foreign::Apfs,
    Foreign::HfsPlus,
    Foreign::Ext,
    Foreign::F2fs,
    Foreign::Btrfs,
];

#[test]
fn the_text_names_what_was_found_and_neither_alarms_nor_advises() {
    let mut texts = vec![
        text(&[], false),
        text(&ALL, false),
        text(&[Foreign::Mbr], true),
    ];
    for foreign in ALL {
        let is = text(&[foreign], false);
        assert!(is.contains(foreign.name()), "{is}");
        let table = matches!(foreign, Foreign::Gpt | Foreign::Mbr);
        assert_eq!(is.contains("without partitions"), table, "{is}");
        texts.push(is);
    }
    for (i, is) in texts.iter().enumerate() {
        assert!(!texts[..i].contains(is), "{is}");
        let lower = is.to_lowercase();
        for word in ["format", "damage", "corrupt", "broken", "erase", "repair"] {
            assert!(!lower.contains(word), "{is}");
        }
    }
    assert_eq!(
        text(&[Foreign::Mbr, Foreign::Ext, Foreign::Btrfs], false),
        "no bcachefs found. This disk has the marks of a partition table (MBR), ext2/ext3/ext4 and btrfs; \
         some may be left from an earlier use. \
         This version reads only bcachefs, and only on a disk without partitions."
    );
    assert_eq!(
        text(&[Foreign::Mbr], true),
        "no bcachefs found. This disk looks like it has a partition table (MBR). \
         A mark of an earlier bcachefs is still there. \
         This version reads only bcachefs, and only on a disk without partitions."
    );
}
