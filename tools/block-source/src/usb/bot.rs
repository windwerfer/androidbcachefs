// SPDX-License-Identifier: GPL-2.0-only
//! Bulk-Only Transport framing (USB Mass Storage Class Bulk-Only Transport 1.0, section 5): the
//! 31-byte Command Block Wrapper that carries a command out, and the 13-byte Command Status
//! Wrapper that answers it. All fields little-endian.

use super::scsi::Command;
use super::{CodecError, exact, field};

pub const CBW_LEN: usize = 31;
pub const CSW_LEN: usize = 13;
/// "USBC" and "USBS", little-endian.
pub const CBW_SIGNATURE: u32 = 0x4342_5355;
pub const CSW_SIGNATURE: u32 = 0x5342_5355;
/// `bmCBWFlags` bit 7: the data stage is device to host. The other bits are reserved, zero.
const FLAG_DATA_IN: u8 = 0x80;
/// `bCBWLUN` holds four bits.
pub const MAX_LUN: u8 = 15;

const CSW_STATUS_PASSED: u8 = 0;
const CSW_STATUS_FAILED: u8 = 1;
const CSW_STATUS_PHASE_ERROR: u8 = 2;

/// A command wrapped for the bulk-out pipe. It is built only from an allow-listed `Command`,
/// whose data stage is data-in or none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cbw {
    tag: u32,
    data_len: u32,
    lun: u8,
    command: Command,
}

impl Cbw {
    /// @command for @lun under @tag, on a disk of @block_size-byte blocks (for a read's length).
    pub fn new(tag: u32, lun: u8, command: Command, block_size: u32) -> Result<Cbw, CodecError> {
        if lun > MAX_LUN {
            return Err(CodecError::Lun(lun));
        }
        Ok(Cbw {
            tag,
            data_len: command.transfer_len(block_size)?,
            lun,
            command,
        })
    }

    pub fn tag(&self) -> u32 {
        self.tag
    }

    /// The bytes of the data-in stage asked for; 0 for none.
    pub fn data_len(&self) -> u32 {
        self.data_len
    }

    pub fn lun(&self) -> u8 {
        self.lun
    }

    pub fn command(&self) -> Command {
        self.command
    }

    pub fn encode(&self) -> [u8; CBW_LEN] {
        let cdb = self.command.cdb();
        let cdb = cdb.as_bytes();
        let mut b = [0; CBW_LEN];
        b[0..4].copy_from_slice(&CBW_SIGNATURE.to_le_bytes());
        b[4..8].copy_from_slice(&self.tag.to_le_bytes());
        b[8..12].copy_from_slice(&self.data_len.to_le_bytes());
        b[12] = if self.data_len > 0 { FLAG_DATA_IN } else { 0 };
        b[13] = self.lun;
        // at most CDB_MAX (16) bytes: fits the length byte and bytes 15-30
        b[14] = cdb.len() as u8;
        b[15..15 + cdb.len()].copy_from_slice(cdb);
        b
    }

    /// A CBW as a device receives it, checked as BOT 6.2.1 asks ("valid" and "meaningful") and
    /// against the allow-list: a direction no command of ours uses is refused too.
    pub fn decode(bytes: &[u8]) -> Result<Cbw, CodecError> {
        let b = exact::<CBW_LEN>(bytes, "CBW")?;
        let signature = u32::from_le_bytes(field(b, 0));
        if signature != CBW_SIGNATURE {
            return Err(CodecError::Signature {
                what: "CBW",
                found: signature,
            });
        }
        let data_len = u32::from_le_bytes(field(b, 8));
        let flags = b[12];
        let flags_ours = if data_len > 0 { FLAG_DATA_IN } else { 0 };
        if flags != flags_ours {
            return Err(CodecError::Flags(flags));
        }
        let lun = b[13];
        if lun > MAX_LUN {
            return Err(CodecError::Lun(lun));
        }
        let cdb_len = b[14];
        let cdb = b[15..]
            .get(..usize::from(cdb_len))
            .filter(|_| cdb_len > 0)
            .ok_or(CodecError::CdbLength(cdb_len))?;
        Ok(Cbw {
            tag: u32::from_le_bytes(field(b, 4)),
            data_len,
            lun,
            command: Command::decode(cdb)?,
        })
    }
}

/// How a command ended, as the CSW says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CswStatus {
    Passed,
    /// The command failed: REQUEST SENSE says why.
    Failed,
    /// Host and device disagree on the exchange: reset recovery.
    PhaseError,
}

/// A command's status, as the bulk-in pipe returns it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Csw {
    pub tag: u32,
    /// The bytes asked for in the data stage that were not transferred.
    pub residue: u32,
    pub status: CswStatus,
}

impl Csw {
    pub fn encode(&self) -> [u8; CSW_LEN] {
        let mut b = [0; CSW_LEN];
        b[0..4].copy_from_slice(&CSW_SIGNATURE.to_le_bytes());
        b[4..8].copy_from_slice(&self.tag.to_le_bytes());
        b[8..12].copy_from_slice(&self.residue.to_le_bytes());
        b[12] = match self.status {
            CswStatus::Passed => CSW_STATUS_PASSED,
            CswStatus::Failed => CSW_STATUS_FAILED,
            CswStatus::PhaseError => CSW_STATUS_PHASE_ERROR,
        };
        b
    }

    /// The answer to @sent, checked as BOT 6.3 asks: 13 bytes, the signature, @sent's tag, a
    /// defined status, and for a passed or failed command a residue not above the length asked.
    /// Any failure is a CSW that is not valid or not meaningful: reset recovery (BOT 5.3.4).
    pub fn decode(bytes: &[u8], sent: &Cbw) -> Result<Csw, CodecError> {
        let b = exact::<CSW_LEN>(bytes, "CSW")?;
        let signature = u32::from_le_bytes(field(b, 0));
        if signature != CSW_SIGNATURE {
            return Err(CodecError::Signature {
                what: "CSW",
                found: signature,
            });
        }
        let tag = u32::from_le_bytes(field(b, 4));
        if tag != sent.tag {
            return Err(CodecError::Tag {
                sent: sent.tag,
                found: tag,
            });
        }
        let residue = u32::from_le_bytes(field(b, 8));
        let status = match b[12] {
            CSW_STATUS_PASSED => CswStatus::Passed,
            CSW_STATUS_FAILED => CswStatus::Failed,
            CSW_STATUS_PHASE_ERROR => CswStatus::PhaseError,
            s => return Err(CodecError::Status(s)),
        };
        if status != CswStatus::PhaseError && residue > sent.data_len {
            return Err(CodecError::Residue {
                residue,
                asked: sent.data_len,
            });
        }
        Ok(Csw {
            tag,
            residue,
            status,
        })
    }
}
