// SPDX-License-Identifier: GPL-2.0-only
//! USB mass storage, read-only (docs/agents/plan-goal5.md section 2): SCSI commands over
//! Bulk-Only Transport. `scsi` builds the allow-listed commands and parses their answers, `bot`
//! wraps them in CBWs and checks CSWs. Both are pure: bytes in, bytes or errors out, no IO.
//! `descriptors` finds the interface and its pipes in the device's descriptors. The IO goes
//! through a `Transport`: `bot::Bot` runs one command and its recovery over it, and `disk::UsbDisk`
//! is the disk, a `BlockRead`. `usbfs::Usbfs` is the transport of a real device.

pub mod bot;
pub mod descriptors;
pub mod disk;
pub mod scsi;
#[cfg(any(target_os = "android", target_os = "linux"))]
pub mod usbfs;

use std::fmt;
use std::time::Duration;

use bcachefs_kernel::os::block_source::{IoCause, SourceError};
use bcachefs_kernel::util::errno::Errno;
use bcachefs_kernel::util::rcu::{DropAnytime, DropAtomic, FreeAnytime, NothingToDetach};

/// One of the interface's two bulk pipes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pipe {
    In,
    Out,
}

/// Why a transfer failed, as the host side reports it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransferError {
    /// The endpoint answered with a stall (`EPIPE`).
    Stall,
    /// No answer within the transfer's timeout (`ETIMEDOUT`).
    Timeout,
    /// The device is no longer there (`ENODEV`; what an unplug gives on the tablet is G24).
    Gone,
    /// The system refused the transfer (`EACCES`, `EPERM`).
    Refused,
    /// Any other OS error number.
    Os(i32),
}

/// The OS error number of @e.
fn errno(e: Errno) -> i32 {
    i32::from(e.get())
}

/// An IO error caused by the OS error @e.
pub(crate) fn os_error(e: Errno) -> SourceError {
    SourceError::Io(IoCause::Os(errno(e)))
}

impl TransferError {
    /// The OS error number it stands for.
    pub fn errno(self) -> i32 {
        match self {
            TransferError::Stall => errno(Errno::EPIPE),
            TransferError::Timeout => errno(Errno::ETIMEDOUT),
            TransferError::Gone => errno(Errno::ENODEV),
            TransferError::Refused => errno(Errno::EACCES),
            TransferError::Os(e) => e,
        }
    }

    /// An IO error of the OS error number it stands for, whatever its kind.
    pub(crate) fn os_error(self) -> SourceError {
        SourceError::Io(IoCause::Os(self.errno()))
    }
}

impl fmt::Display for TransferError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TransferError::Stall => write!(f, "stall"),
            TransferError::Timeout => write!(f, "timeout"),
            TransferError::Gone => write!(f, "device gone"),
            TransferError::Refused => write!(f, "access refused"),
            TransferError::Os(e) => write!(f, "{}", IoCause::Os(*e)),
        }
    }
}

impl From<TransferError> for SourceError {
    fn from(e: TransferError) -> SourceError {
        match e {
            TransferError::Timeout => SourceError::Timeout,
            TransferError::Gone => SourceError::Gone,
            TransferError::Refused => SourceError::Refused,
            TransferError::Stall | TransferError::Os(_) => e.os_error(),
        }
    }
}

/// How the BOT interface of one device is reached: bulk transfers on its two pipes and the only
/// control requests sent, none of which changes the medium (plan-goal5 section 2.2). `Usbfs`
/// on Android and Linux, `UsbSim` in the host tests. A source holds it, so it frees as a
/// source does.
pub trait Transport: Send + FreeAnytime + DropAnytime + DropAtomic + NothingToDetach {
    /// At most @buf's length from the bulk IN pipe: the bytes received.
    fn bulk_in(&mut self, buf: &mut [u8], timeout: Duration) -> Result<usize, TransferError>;
    /// @data to the bulk OUT pipe: the bytes sent.
    fn bulk_out(&mut self, data: &[u8], timeout: Duration) -> Result<usize, TransferError>;
    /// `CLEAR_FEATURE(ENDPOINT_HALT)` on @pipe, the host's data toggle reset with it.
    fn clear_halt(&mut self, pipe: Pipe) -> Result<(), TransferError>;
    /// Bulk-Only Mass Storage Reset, class request 0xFF to the interface (BOT 3.1).
    fn reset(&mut self, timeout: Duration) -> Result<(), TransferError>;
    /// GET MAX LUN, class request 0xFE to the interface (BOT 3.2): the byte answered, `None` if
    /// the device answered with no data.
    fn get_max_lun(&mut self, timeout: Duration) -> Result<Option<u8>, TransferError>;
}

/// Why bytes from or for a USB mass-storage device could not be encoded or decoded. Everything a
/// device sends is input: a bad answer is one of these, never a panic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CodecError {
    /// @what is @got bytes long; at least @needed are read from it.
    Short {
        what: &'static str,
        needed: usize,
        got: usize,
    },
    /// @what has exactly @expected bytes, not @got.
    Length {
        what: &'static str,
        expected: usize,
        got: usize,
    },
    /// @what does not start with its signature.
    Signature { what: &'static str, found: u32 },
    /// A CSW answers another CBW than the one sent.
    Tag { sent: u32, found: u32 },
    /// A CSW status that BOT does not define.
    Status(u8),
    /// A CSW claims more bytes were not transferred than were asked for.
    Residue { residue: u32, asked: u32 },
    /// A LUN above BOT's four bits.
    Lun(u8),
    /// A CBW's command block length outside 1-16.
    CdbLength(u8),
    /// A CBW's flags with reserved bits set, or a direction no allow-listed command uses.
    Flags(u8),
    /// A command block whose opcode is not on the allow-list.
    NotAllowed(u8),
    /// An allow-listed command block with fields set that the encoder never sets.
    CdbLayout { opcode: u8 },
    /// A read of no blocks.
    EmptyRead,
    /// A read whose last block is past the largest LBA.
    ReadRange { lba: u64, blocks: u32 },
    /// A read of more bytes than a CBW's 32-bit transfer length holds.
    TransferTooLarge { blocks: u32, block_size: u32 },
    /// A capacity whose bytes do not fit in 64 bits.
    CapacityOverflow { last_lba: u64, block_size: u32 },
    /// A capacity that is no source's (`check_geometry`).
    Geometry(SourceError),
    /// Sense data in a response format that SPC does not define.
    SenseFormat(u8),
    /// INQUIRY names something other than a direct-access block device that is present.
    NotDirectAccess { qualifier: u8, device_type: u8 },
}

impl fmt::Display for CodecError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CodecError::Short { what, needed, got } => {
                write!(f, "{what}: {got} bytes, at least {needed} needed")
            }
            CodecError::Length {
                what,
                expected,
                got,
            } => write!(f, "{what}: {got} bytes, not {expected}"),
            CodecError::Signature { what, found } => {
                write!(f, "{what}: bad signature {found:#010x}")
            }
            CodecError::Tag { sent, found } => {
                write!(
                    f,
                    "CSW: tag {found:#010x} answers no CBW sent (sent {sent:#010x})"
                )
            }
            CodecError::Status(s) => write!(f, "CSW: undefined status {s:#04x}"),
            CodecError::Residue { residue, asked } => {
                write!(f, "CSW: residue {residue} above the {asked} bytes asked")
            }
            CodecError::Lun(lun) => write!(f, "LUN {lun} above 15"),
            CodecError::CdbLength(len) => write!(f, "CBW: command block length {len} not 1-16"),
            CodecError::Flags(flags) => write!(f, "CBW: flags {flags:#04x} not data-in or none"),
            CodecError::NotAllowed(op) => {
                write!(
                    f,
                    "SCSI opcode {op:#04x} is not on the read-only allow-list"
                )
            }
            CodecError::CdbLayout { opcode } => {
                write!(
                    f,
                    "SCSI opcode {opcode:#04x}: command block fields never sent"
                )
            }
            CodecError::EmptyRead => write!(f, "a read of no blocks"),
            CodecError::ReadRange { lba, blocks } => {
                write!(
                    f,
                    "read of {blocks} blocks at LBA {lba} ends past the largest LBA"
                )
            }
            CodecError::TransferTooLarge { blocks, block_size } => write!(
                f,
                "read of {blocks} blocks of {block_size} bytes is above a CBW's transfer length"
            ),
            CodecError::CapacityOverflow {
                last_lba,
                block_size,
            } => write!(
                f,
                "capacity: last LBA {last_lba} in blocks of {block_size} is above 2^64 bytes"
            ),
            CodecError::Geometry(e) => write!(f, "capacity: {e}"),
            CodecError::SenseFormat(code) => {
                write!(f, "sense data: undefined response code {code:#04x}")
            }
            CodecError::NotDirectAccess {
                qualifier,
                device_type,
            } => write!(
                f,
                "INQUIRY: qualifier {qualifier}, device type {device_type:#04x}: \
                 not a direct-access block device; only disks are read"
            ),
        }
    }
}

impl std::error::Error for CodecError {}

/// The first @N bytes of @bytes, or `Short` naming @what.
fn first<'a, const N: usize>(
    bytes: &'a [u8],
    what: &'static str,
) -> Result<&'a [u8; N], CodecError> {
    bytes.first_chunk::<N>().ok_or(CodecError::Short {
        what,
        needed: N,
        got: bytes.len(),
    })
}

/// @bytes as exactly @N bytes, or `Length` naming @what.
fn exact<'a, const N: usize>(
    bytes: &'a [u8],
    what: &'static str,
) -> Result<&'a [u8; N], CodecError> {
    <&[u8; N]>::try_from(bytes).map_err(|_| CodecError::Length {
        what,
        expected: N,
        got: bytes.len(),
    })
}

/// The @N bytes of @bytes from @at; the callers' offsets are constants inside their arrays.
fn field<const N: usize>(bytes: &[u8], at: usize) -> [u8; N] {
    let mut out = [0; N];
    out.copy_from_slice(&bytes[at..at + N]);
    out
}

#[cfg(test)]
mod tests;
