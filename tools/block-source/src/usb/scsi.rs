// SPDX-License-Identifier: GPL-2.0-only
//! SCSI for a read-only disk (plan-goal5 section 2.2): the only commands that can be built are
//! the seven of the allow-list, all data-in or no data, and the parsers of their answers. Layouts:
//! SPC-4 (INQUIRY, REQUEST SENSE, TEST UNIT READY) and SBC-3 (READ CAPACITY, READ).

use std::fmt;

use bcachefs_kernel::os::block_source::{IoCause, check_geometry};

use super::{CodecError, exact, field, first};

pub const OP_TEST_UNIT_READY: u8 = 0x00;
pub const OP_REQUEST_SENSE: u8 = 0x03;
pub const OP_INQUIRY: u8 = 0x12;
pub const OP_READ_CAPACITY_10: u8 = 0x25;
pub const OP_READ_10: u8 = 0x28;
pub const OP_READ_16: u8 = 0x88;
/// SERVICE ACTION IN(16); READ CAPACITY(16) is its service action 0x10.
pub const OP_SERVICE_ACTION_IN_16: u8 = 0x9E;
pub const SA_READ_CAPACITY_16: u8 = 0x10;

/// The answer lengths asked for: standard INQUIRY data, fixed-format sense data, and the
/// parameter data of READ CAPACITY(10) and (16).
pub const INQUIRY_LEN: u16 = 36;
pub const SENSE_LEN: u8 = 18;
pub const CAPACITY_10_LEN: u32 = 8;
pub const CAPACITY_16_LEN: u32 = 32;

/// The longest command block BOT carries, and the lengths of ours.
pub const CDB_MAX: usize = 16;
const CDB6: usize = 6;
const CDB10: usize = 10;
const CDB16: usize = 16;

/// READ CAPACITY(10)'s last LBA when the disk is too large for it: ask READ CAPACITY(16).
const CAPACITY_10_ASK_16: u32 = u32::MAX;

/// A command on the allow-list. There is no other way to build a command block, so none that
/// writes, changes or locks the medium can be sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    TestUnitReady,
    /// Fixed-format sense data, `SENSE_LEN` bytes.
    RequestSense,
    /// Standard INQUIRY data, `INQUIRY_LEN` bytes.
    Inquiry,
    ReadCapacity10,
    ReadCapacity16,
    Read10 {
        lba: u32,
        blocks: u16,
    },
    Read16 {
        lba: u64,
        blocks: u32,
    },
}

impl Command {
    /// A read of @blocks blocks from @lba: READ(10) when it fits, READ(16) otherwise.
    pub fn read(lba: u64, blocks: u32) -> Result<Command, CodecError> {
        if blocks == 0 {
            return Err(CodecError::EmptyRead);
        }
        let last = lba
            .checked_add(u64::from(blocks - 1))
            .ok_or(CodecError::ReadRange { lba, blocks })?;
        match (u32::try_from(lba), u16::try_from(blocks)) {
            (Ok(lba), Ok(blocks)) if u32::try_from(last).is_ok() => {
                Ok(Command::Read10 { lba, blocks })
            }
            _ => Ok(Command::Read16 { lba, blocks }),
        }
    }

    pub fn opcode(&self) -> u8 {
        match self {
            Command::TestUnitReady => OP_TEST_UNIT_READY,
            Command::RequestSense => OP_REQUEST_SENSE,
            Command::Inquiry => OP_INQUIRY,
            Command::ReadCapacity10 => OP_READ_CAPACITY_10,
            Command::ReadCapacity16 => OP_SERVICE_ACTION_IN_16,
            Command::Read10 { .. } => OP_READ_10,
            Command::Read16 { .. } => OP_READ_16,
        }
    }

    /// Its name as the SCSI standards write it, for logs.
    pub fn name(&self) -> &'static str {
        match self {
            Command::TestUnitReady => "TEST UNIT READY",
            Command::RequestSense => "REQUEST SENSE",
            Command::Inquiry => "INQUIRY",
            Command::ReadCapacity10 => "READ CAPACITY(10)",
            Command::ReadCapacity16 => "READ CAPACITY(16)",
            Command::Read10 { .. } => "READ(10)",
            Command::Read16 { .. } => "READ(16)",
        }
    }

    /// The bytes of its data-in stage on a disk of @block_size-byte blocks (only reads use it);
    /// 0 for no data stage.
    pub fn transfer_len(&self, block_size: u32) -> Result<u32, CodecError> {
        let blocks = match *self {
            Command::TestUnitReady => return Ok(0),
            Command::RequestSense => return Ok(u32::from(SENSE_LEN)),
            Command::Inquiry => return Ok(u32::from(INQUIRY_LEN)),
            Command::ReadCapacity10 => return Ok(CAPACITY_10_LEN),
            Command::ReadCapacity16 => return Ok(CAPACITY_16_LEN),
            Command::Read10 { blocks, .. } => u32::from(blocks),
            Command::Read16 { blocks, .. } => blocks,
        };
        blocks
            .checked_mul(block_size)
            .ok_or(CodecError::TransferTooLarge { blocks, block_size })
    }

    /// Its command block: LUN 0 in the CDB (BOT carries the LUN in the CBW), no flags, control 0.
    pub fn cdb(&self) -> Cdb {
        let mut b = [0; CDB_MAX];
        b[0] = self.opcode();
        let len = match *self {
            Command::TestUnitReady => CDB6,
            Command::RequestSense => {
                b[4] = SENSE_LEN;
                CDB6
            }
            Command::Inquiry => {
                b[3..5].copy_from_slice(&INQUIRY_LEN.to_be_bytes());
                CDB6
            }
            Command::ReadCapacity10 => CDB10,
            Command::ReadCapacity16 => {
                b[1] = SA_READ_CAPACITY_16;
                b[10..14].copy_from_slice(&CAPACITY_16_LEN.to_be_bytes());
                CDB16
            }
            Command::Read10 { lba, blocks } => {
                b[2..6].copy_from_slice(&lba.to_be_bytes());
                b[7..9].copy_from_slice(&blocks.to_be_bytes());
                CDB10
            }
            Command::Read16 { lba, blocks } => {
                b[2..10].copy_from_slice(&lba.to_be_bytes());
                b[10..14].copy_from_slice(&blocks.to_be_bytes());
                CDB16
            }
        };
        Cdb { bytes: b, len }
    }

    /// The command whose block @cdb is, exactly as `cdb()` builds it; any other opcode, length or
    /// field is refused. For a device on the other side of the bus (a simulator, a log check).
    pub fn decode(cdb: &[u8]) -> Result<Command, CodecError> {
        let opcode = first::<1>(cdb, "command block")?[0];
        let cmd = match opcode {
            OP_TEST_UNIT_READY => {
                exact::<CDB6>(cdb, "TEST UNIT READY")?;
                Command::TestUnitReady
            }
            OP_REQUEST_SENSE => {
                exact::<CDB6>(cdb, "REQUEST SENSE")?;
                Command::RequestSense
            }
            OP_INQUIRY => {
                exact::<CDB6>(cdb, "INQUIRY")?;
                Command::Inquiry
            }
            OP_READ_CAPACITY_10 => {
                exact::<CDB10>(cdb, "READ CAPACITY(10)")?;
                Command::ReadCapacity10
            }
            OP_SERVICE_ACTION_IN_16 => {
                let b = exact::<CDB16>(cdb, "SERVICE ACTION IN(16)")?;
                if b[1] != SA_READ_CAPACITY_16 {
                    return Err(CodecError::NotAllowed(opcode));
                }
                Command::ReadCapacity16
            }
            OP_READ_10 => {
                let b = exact::<CDB10>(cdb, "READ(10)")?;
                Command::Read10 {
                    lba: u32::from_be_bytes(field(b, 2)),
                    blocks: u16::from_be_bytes(field(b, 7)),
                }
            }
            OP_READ_16 => {
                let b = exact::<CDB16>(cdb, "READ(16)")?;
                Command::Read16 {
                    lba: u64::from_be_bytes(field(b, 2)),
                    blocks: u32::from_be_bytes(field(b, 10)),
                }
            }
            _ => return Err(CodecError::NotAllowed(opcode)),
        };
        if cmd.cdb().as_bytes() != cdb {
            return Err(CodecError::CdbLayout { opcode });
        }
        Ok(cmd)
    }
}

/// A command block: up to `CDB_MAX` bytes, as a CBW carries it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cdb {
    bytes: [u8; CDB_MAX],
    len: usize,
}

impl Cdb {
    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes[..self.len]
    }
}

/// Peripheral qualifier 0: a device of the type named is connected to this LUN.
const QUALIFIER_CONNECTED: u8 = 0;
/// Peripheral device type 0x00: direct-access block device (a disk).
const TYPE_DIRECT_ACCESS: u8 = 0x00;
const REMOVABLE_BIT: u8 = 0x80;

/// Standard INQUIRY data: what the device says it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Inquiry {
    pub qualifier: u8,
    pub device_type: u8,
    pub removable: bool,
    /// The identification strings, printable ASCII only (anything else is `?`), trailing spaces
    /// trimmed: they go to the log.
    pub vendor: String,
    pub product: String,
    pub revision: String,
}

impl Inquiry {
    /// The first `INQUIRY_LEN` bytes of @bytes: the fields that the standard data always has.
    pub fn parse(bytes: &[u8]) -> Result<Inquiry, CodecError> {
        let b = first::<{ INQUIRY_LEN as usize }>(bytes, "INQUIRY data")?;
        Ok(Inquiry {
            qualifier: b[0] >> 5,
            device_type: b[0] & 0x1F,
            removable: b[1] & REMOVABLE_BIT != 0,
            vendor: printable(&b[8..16]),
            product: printable(&b[16..32]),
            revision: printable(&b[32..36]),
        })
    }

    /// `Ok` for a disk that is present; the only kind the MVP reads (plan-goal5 section 2.1).
    pub fn check_direct_access(&self) -> Result<(), CodecError> {
        if self.qualifier != QUALIFIER_CONNECTED || self.device_type != TYPE_DIRECT_ACCESS {
            return Err(CodecError::NotDirectAccess {
                qualifier: self.qualifier,
                device_type: self.device_type,
            });
        }
        Ok(())
    }
}

fn printable(bytes: &[u8]) -> String {
    let s: String = bytes
        .iter()
        .map(|&c| {
            if c.is_ascii_graphic() || c == b' ' {
                char::from(c)
            } else {
                '?'
            }
        })
        .collect();
    s.trim_end_matches(' ').to_owned()
}

/// A disk's size: its blocks and their length, checked as a source's geometry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Capacity {
    blocks: u64,
    block_size: u32,
}

impl Capacity {
    /// From READ CAPACITY's last LBA (the answer names the last block, not the count).
    fn from_last(last_lba: u64, block_size: u32) -> Result<Capacity, CodecError> {
        let overflow = CodecError::CapacityOverflow {
            last_lba,
            block_size,
        };
        let blocks = last_lba.checked_add(1).ok_or(overflow.clone())?;
        let bytes = blocks.checked_mul(u64::from(block_size)).ok_or(overflow)?;
        check_geometry(bytes, block_size).map_err(CodecError::Geometry)?;
        Ok(Capacity { blocks, block_size })
    }

    pub fn blocks(&self) -> u64 {
        self.blocks
    }

    pub fn block_size(&self) -> u32 {
        self.block_size
    }

    /// Its size in bytes; `from_last` checked that it fits.
    pub fn bytes(&self) -> u64 {
        self.blocks * u64::from(self.block_size)
    }
}

/// READ CAPACITY(10)'s answer: the capacity, or too large a disk for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Capacity10 {
    Known(Capacity),
    /// The last LBA does not fit in 32 bits: ask READ CAPACITY(16).
    AskSixteen,
}

/// READ CAPACITY(10) parameter data: last LBA and block length, big-endian.
pub fn parse_capacity_10(bytes: &[u8]) -> Result<Capacity10, CodecError> {
    let b = first::<{ CAPACITY_10_LEN as usize }>(bytes, "READ CAPACITY(10) data")?;
    let last_lba = u32::from_be_bytes(field(b, 0));
    if last_lba == CAPACITY_10_ASK_16 {
        return Ok(Capacity10::AskSixteen);
    }
    let block_size = u32::from_be_bytes(field(b, 4));
    Capacity::from_last(u64::from(last_lba), block_size).map(Capacity10::Known)
}

/// The bytes of READ CAPACITY(16) parameter data that are read: last LBA and block length.
const CAPACITY_16_USED: usize = 12;

/// READ CAPACITY(16) parameter data: the first `CAPACITY_16_USED` bytes; the protection and
/// physical-block fields after them change nothing for a reader that asks no protection data.
pub fn parse_capacity_16(bytes: &[u8]) -> Result<Capacity, CodecError> {
    let b = first::<CAPACITY_16_USED>(bytes, "READ CAPACITY(16) data")?;
    Capacity::from_last(
        u64::from_be_bytes(field(b, 0)),
        u32::from_be_bytes(field(b, 8)),
    )
}

/// Sense keys and additional sense codes that plan-goal5 section 2.4 acts on.
pub const KEY_NOT_READY: u8 = 0x2;
pub const KEY_UNIT_ATTENTION: u8 = 0x6;
/// ASC 0x04, ASCQ 0x01: logical unit is in process of becoming ready.
pub const ASC_NOT_READY: u8 = 0x04;
pub const ASCQ_BECOMING_READY: u8 = 0x01;
/// ASC 0x28: not ready to ready change, medium may have changed.
pub const ASC_MEDIUM_MAY_HAVE_CHANGED: u8 = 0x28;

const SENSE_CODE_MASK: u8 = 0x7F;
const SENSE_FIXED_CURRENT: u8 = 0x70;
const SENSE_FIXED_DEFERRED: u8 = 0x71;
const SENSE_DESC_CURRENT: u8 = 0x72;
const SENSE_DESC_DEFERRED: u8 = 0x73;
const SENSE_KEY_MASK: u8 = 0x0F;
/// Fixed format holds ASC and ASCQ in bytes 12 and 13; descriptor format in bytes 2 and 3.
const SENSE_FIXED_USED: usize = 14;
const SENSE_DESC_USED: usize = 4;

/// What REQUEST SENSE says went wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sense {
    pub key: u8,
    pub asc: u8,
    pub ascq: u8,
    /// About an earlier command than the last one.
    pub deferred: bool,
}

impl Sense {
    /// Fixed-format sense data, or descriptor format from a device that sends it though fixed
    /// was asked; the bytes up to ASCQ must be there.
    pub fn parse(bytes: &[u8]) -> Result<Sense, CodecError> {
        let code = first::<1>(bytes, "sense data")?[0] & SENSE_CODE_MASK;
        match code {
            SENSE_FIXED_CURRENT | SENSE_FIXED_DEFERRED => {
                let b = first::<SENSE_FIXED_USED>(bytes, "fixed-format sense data")?;
                Ok(Sense {
                    key: b[2] & SENSE_KEY_MASK,
                    asc: b[12],
                    ascq: b[13],
                    deferred: code == SENSE_FIXED_DEFERRED,
                })
            }
            SENSE_DESC_CURRENT | SENSE_DESC_DEFERRED => {
                let b = first::<SENSE_DESC_USED>(bytes, "descriptor-format sense data")?;
                Ok(Sense {
                    key: b[1] & SENSE_KEY_MASK,
                    asc: b[2],
                    ascq: b[3],
                    deferred: code == SENSE_DESC_DEFERRED,
                })
            }
            _ => Err(CodecError::SenseFormat(code)),
        }
    }
}

/// The cause, and "deferred" for one about an earlier command: acted on as this command's, the
/// only one a read-only disk can fail with, but said.
impl fmt::Display for Sense {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", IoCause::from(*self))?;
        if self.deferred {
            write!(f, " (deferred: about an earlier command)")?;
        }
        Ok(())
    }
}

impl From<Sense> for IoCause {
    fn from(s: Sense) -> IoCause {
        IoCause::Sense {
            key: s.key,
            asc: s.asc,
            ascq: s.ascq,
        }
    }
}
