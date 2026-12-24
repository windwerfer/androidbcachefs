// SPDX-License-Identifier: GPL-2.0-only
//! What is on a disk that holds no bcachefs filesystem, by a few marks at its start (plan-goal6 4.2):
//! named for the user, never read further. A partition table is named, not followed (docs/gaps.md G27).
//! Where each mark is, where that is written down and what counts if there are several: that section.

use abfs_fs_read::Error;
use bcachefs_kernel::os::block_source::{BlockSource, SourceError};
use bcachefs_kernel::sb::io::{BCACHE_MAGIC, BCHFS_MAGIC};

use crate::error::{AppError, Kind, source_kind};

/// The start of the disk that is looked at: all marks but btrfs's are in it.
const START_BYTES: usize = 8192;
/// Where btrfs has its superblock, and how much of it is looked at.
const BTRFS_AT: u64 = 64 << 10;
const BTRFS_BYTES: usize = 512;

/// The unit of an MBR entry's start, at least: a disk of larger sectors counts in those.
const SECTOR_BYTES: u64 = 512;
const TABLE_AT: usize = 446;
const ENTRY_BYTES: usize = 16;
/// The type of the MBR entry that covers a disk with a GPT.
const PROTECTIVE: u8 = 0xee;

/// BitLocker's identifiers as on the disk: the usual one, and that of "used disk space only".
const BITLOCKER_IDS: [[u8; 16]; 2] = [
    [
        0x3b, 0xd6, 0x67, 0x49, 0x29, 0x2e, 0xd8, 0x4a, 0x83, 0x99, 0xf6, 0xa3, 0x39, 0xe3, 0xd0,
        0x01,
    ],
    [
        0x3b, 0x4d, 0xa8, 0x92, 0x80, 0xdd, 0x0e, 0x4d, 0x9e, 0x4e, 0xb1, 0xe3, 0x28, 0x4e, 0xae,
        0xd8,
    ],
];

/// What a disk has the marks of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Foreign {
    Gpt,
    Mbr,
    BitLocker,
    Ntfs,
    ExFat,
    Fat,
    Luks,
    Xfs,
    Apfs,
    HfsPlus,
    Ext,
    F2fs,
    Btrfs,
}

impl Foreign {
    fn name(self) -> &'static str {
        match self {
            Foreign::Gpt => "a partition table (GPT)",
            Foreign::Mbr => "a partition table (MBR)",
            Foreign::BitLocker => "BitLocker encryption",
            Foreign::Ntfs => "NTFS",
            Foreign::ExFat => "exFAT",
            Foreign::Fat => "FAT",
            Foreign::Luks => "LUKS encryption",
            Foreign::Xfs => "XFS",
            Foreign::Apfs => "APFS (macOS)",
            Foreign::HfsPlus => "HFS+ (macOS)",
            Foreign::Ext => "ext2/ext3/ext4",
            Foreign::F2fs => "F2FS",
            Foreign::Btrfs => "btrfs",
        }
    }
}

/// The first bytes of a disk of @size bytes; what a shorter disk does not have is zero, which is part
/// of no mark. The bytes are on the heap: the threads that open disks have small stacks.
struct Start {
    size: u64,
    /// [`START_BYTES`] and [`BTRFS_BYTES`] long, whatever the disk's size.
    bytes: Vec<u8>,
    btrfs: Vec<u8>,
}

impl Start {
    /// A disk of @size bytes, all of them zero.
    fn blank(size: u64) -> Start {
        Start {
            size,
            bytes: vec![0; START_BYTES],
            btrfs: vec![0; BTRFS_BYTES],
        }
    }

    fn read(source: &dyn BlockSource) -> Result<Start, SourceError> {
        let mut start = Start::blank(source.size());
        let there = usize::try_from(start.size).map_or(START_BYTES, |n| n.min(START_BYTES));
        source.read_at(0, &mut start.bytes[..there])?;
        if start.size >= BTRFS_AT + BTRFS_BYTES as u64 {
            source.read_at(BTRFS_AT, &mut start.btrfs)?;
        }
        Ok(start)
    }

    fn has(&self, at: usize, mark: &[u8]) -> bool {
        self.bytes[at..].starts_with(mark)
    }

    fn le16(&self, at: usize) -> u16 {
        u16::from_le_bytes([self.bytes[at], self.bytes[at + 1]])
    }

    fn be16(&self, at: usize) -> u16 {
        self.le16(at).swap_bytes()
    }

    fn le32(&self, at: usize) -> u32 {
        u32::from(self.le16(at)) | u32::from(self.le16(at + 2)) << 16
    }

    /// Whether a superblock or its layout says it is bcachefs's, whatever else is wrong with it.
    fn is_bcachefs(&self) -> bool {
        const LAYOUT_AT: usize = 3584;
        const SUPER_MAGIC_AT: usize = 4096 + 24;
        [LAYOUT_AT, SUPER_MAGIC_AT]
            .iter()
            .any(|at| self.has(*at, &BCHFS_MAGIC) || self.has(*at, &BCACHE_MAGIC))
    }

    /// The mark at the end of a boot sector, an MBR's among them.
    fn is_boot_sector(&self) -> bool {
        self.has(510, &[0x55, 0xaa])
    }

    /// The bytes per sector that a boot sector states.
    fn has_sector_size(&self) -> bool {
        matches!(self.le16(11), 512 | 1024 | 2048 | 4096)
    }

    fn is_bitlocker(&self) -> bool {
        self.has(3, b"-FVE-FS-")
            || self.has(3, b"MSWIN4.1") && BITLOCKER_IDS.iter().any(|id| self.has(424, id))
    }

    fn is_ntfs(&self) -> bool {
        self.has(3, b"NTFS    ") && self.has_sector_size()
    }

    fn is_exfat(&self) -> bool {
        self.has(3, b"EXFAT   ") && self.has(11, &[0; 53]) && self.is_boot_sector()
    }

    /// FAT has no mark of its own: its name need not be there, so the numbers that go before count.
    fn is_fat(&self) -> bool {
        let (cluster, reserved, tables, media) = (
            self.bytes[13],
            self.le16(14),
            self.bytes[16],
            self.bytes[21],
        );
        let named = self.has(54, b"FAT") || self.has(82, b"FAT32   ");
        let other = self.has(54, b"JFS     ") || self.has(54, b"HPFS    ");
        self.has_sector_size()
            && cluster.is_power_of_two()
            && reserved != 0
            && tables != 0
            && (media == 0xf0 || media >= 0xf8)
            && (named || self.is_boot_sector() && !other)
    }

    /// The filesystem whose boot sector the disk begins with.
    fn boot_sector_of(&self) -> Option<Foreign> {
        [
            (self.is_bitlocker(), Foreign::BitLocker),
            (self.is_ntfs(), Foreign::Ntfs),
            (self.is_exfat(), Foreign::ExFat),
            (self.is_fat(), Foreign::Fat),
        ]
        .into_iter()
        .find_map(|(is, foreign)| is.then_some(foreign))
    }

    /// The types of the partitions in the MBR, if the first sector is one: none if it cannot be. An entry that
    /// begins with the disk is no partition: FAT's formatter writes one for Windows (`mkfs.fat --mbr`).
    fn partitions(&self) -> Vec<u8> {
        let entries = [0, 1, 2, 3].map(|i| TABLE_AT + i * ENTRY_BYTES);
        let is_table = |at: &usize| matches!(self.bytes[*at], 0 | 0x80);
        if !self.is_boot_sector() || !entries.iter().all(is_table) {
            return Vec::new();
        }
        let is_partition = |at: &usize| {
            let (kind, first, sectors) =
                (self.bytes[at + 4], self.le32(at + 8), self.le32(at + 12));
            let begin = u64::from(first) * SECTOR_BYTES;
            kind != 0 && sectors != 0 && first != 0 && begin < self.size
        };
        let there = entries.into_iter().filter(is_partition);
        there.map(|at| self.bytes[at + 4]).collect()
    }

    /// A GPT's header is in the second sector, of 512 or 4096 bytes.
    fn has_gpt_header(&self) -> bool {
        [512, 4096].iter().any(|at| self.has(*at, b"EFI PART"))
    }

    fn is_luks(&self) -> bool {
        self.has(0, b"LUKS\xba\xbe") && matches!(self.be16(6), 1 | 2)
    }

    fn is_apfs(&self) -> bool {
        self.has(32, b"NXSB") && matches!(self.le32(36), 4096..=65536)
    }

    fn is_hfs_plus(&self) -> bool {
        (self.has(1024, b"H+") || self.has(1024, b"HX")) && matches!(self.be16(1026), 4 | 5)
    }

    /// Its mark has only two bytes, so three numbers that go with it count too.
    fn is_ext(&self) -> bool {
        const AT: usize = 1024;
        const LOG_BLOCK_MAX: u32 = 6;
        self.has(AT + 56, &[0x53, 0xef])
            && self.le32(AT + 24) <= LOG_BLOCK_MAX
            && self.le32(AT + 32) != 0
            && self.le32(AT + 40) != 0
    }

    /// All that the disk has the marks of, but what is known to be older than the partition table.
    fn marks(&self) -> Vec<Foreign> {
        let partitions = self.partitions();
        let protective = partitions.contains(&PROTECTIVE);
        let mut found = Vec::new();
        if protective && self.has_gpt_header() {
            found.push(Foreign::Gpt);
        } else {
            found.extend(self.boot_sector_of());
            if !partitions.is_empty() {
                let table = if protective {
                    Foreign::Gpt
                } else {
                    Foreign::Mbr
                };
                found.push(table);
            }
        }
        // These write the whole first sector: with a table in it, the table came later.
        let first = partitions.is_empty();
        let others = [
            (first && self.is_luks(), Foreign::Luks),
            (first && self.has(0, b"XFSB"), Foreign::Xfs),
            (first && self.is_apfs(), Foreign::Apfs),
            (self.is_hfs_plus(), Foreign::HfsPlus),
            (self.is_ext(), Foreign::Ext),
            (self.has(1024, &[0x10, 0x20, 0xf5, 0xf2]), Foreign::F2fs),
            (self.btrfs[64..].starts_with(b"_BHRfS_M"), Foreign::Btrfs),
        ];
        found.extend(
            others
                .iter()
                .filter(|(is, _)| *is)
                .map(|(_, foreign)| *foreign),
        );
        found
    }
}

/// What the user is told of a disk without bcachefs that has the marks @found.
fn text(found: &[Foreign]) -> String {
    let names: Vec<&str> = found.iter().map(|f| f.name()).collect();
    let is = match names.as_slice() {
        [] => "What is on this disk is not known to this app.".to_string(),
        [name] => format!("This disk looks like it has {name}."),
        [names @ .., last] => format!(
            "This disk has the marks of {} and {last}; some may be left from an earlier use.",
            names.join(", ")
        ),
    };
    let reads = if found.contains(&Foreign::Gpt) || found.contains(&Foreign::Mbr) {
        "This version reads only bcachefs, and only on a disk without partitions."
    } else {
        "This app reads only bcachefs."
    };
    format!("no bcachefs found. {is} {reads}")
}

/// The error for the disk @source, named @device, whose bcachefs superblock could not be read for @e:
/// what else is there, unless a read failed or there is a superblock of bcachefs after all.
pub fn refusal(source: &dyn BlockSource, device: &str, e: &Error) -> AppError {
    let superblock = AppError::fs(e, Kind::Io);
    if !matches!(
        e.device_error(),
        None | Some(SourceError::OutOfRange { .. })
    ) {
        return superblock;
    }
    match Start::read(source) {
        Ok(start) if start.is_bcachefs() => superblock,
        Ok(start) => AppError::new(
            Kind::Unsupported,
            format!("{device}: {}", text(&start.marks())),
        ),
        Err(e) => AppError::new(
            source_kind(&e),
            format!("{device}: reading the start of the disk: {e}"),
        ),
    }
}

#[cfg(test)]
mod tests;
