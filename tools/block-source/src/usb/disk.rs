// SPDX-License-Identifier: GPL-2.0-only
//! `UsbDisk`: LUN 0 of a USB mass-storage device as a `BlockRead` (plan-goal5 sections 2.1-2.4).
//! `Aligned<UsbDisk<T>>` is the engine's block source.

use std::fmt;
use std::sync::{Mutex, MutexGuard};

use bcachefs_kernel::os::block_source::{BlockRead, IoCause, SourceError, check_range};
use bcachefs_kernel::util::errno::Errno;

use super::bot::{Bot, Timing};
use super::scsi::{
    CAPACITY_10_LEN, CAPACITY_16_LEN, Capacity, Capacity10, Command, INQUIRY_LEN, Inquiry,
    parse_capacity_10, parse_capacity_16,
};
use super::{CodecError, Transport};

/// The most bytes one READ asks for: Linux usb-storage's default `max_sectors`, 240 sectors of
/// 512 bytes (`drivers/usb/storage/scsiglue.c`; docs/agents/choices.md, g5-s2-bot).
pub const TRANSFER_LIMIT_BYTES: u32 = 240 * 512;
/// Times a command is sent again for a unit attention or a unit becoming ready: sd's
/// `SD_MAX_RETRIES` (`drivers/scsi/sd.h`).
pub const SENSE_RETRIES: u32 = 5;
/// Times TEST UNIT READY is sent again at open, with `Timing::not_ready` between tries of a unit
/// becoming ready: about one command timeout in all (choices.md, g5-s2-bot).
pub const READY_RETRIES: u32 = 30;

/// Why a device could not be opened as a disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InitError {
    /// @command failed.
    Command {
        command: &'static str,
        error: SourceError,
    },
    /// @command's answer is not one a disk that is read gives.
    Answer {
        command: &'static str,
        error: CodecError,
    },
}

impl fmt::Display for InitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            InitError::Command { command, error } => write!(f, "{command}: {error}"),
            InitError::Answer { command, error } => write!(f, "{command}: {error}"),
        }
    }
}

impl std::error::Error for InitError {}

/// LUN 0 of a Bulk-Only SCSI device, read-only: only the allow-listed commands are sent. One read
/// at a time: the exchange holds the lock from the CBW to the CSW.
pub struct UsbDisk<T> {
    name: String,
    inquiry: Inquiry,
    capacity: Capacity,
    max_lun: u8,
    max_blocks: u32,
    bot: Mutex<Bot<T>>,
}

impl<T: Transport> UsbDisk<T> {
    /// The disk behind @transport, named @name in messages ("usb:1-1.2"), with Linux's timing.
    pub fn open(transport: T, name: &str) -> Result<UsbDisk<T>, InitError> {
        UsbDisk::open_with(transport, name, Timing::LINUX)
    }

    /// As `open`, with @timing: GET MAX LUN, INQUIRY of a direct-access device, TEST UNIT READY
    /// until ready, READ CAPACITY(10), and (16) if the disk is too large for (10).
    pub fn open_with(transport: T, name: &str, timing: Timing) -> Result<UsbDisk<T>, InitError> {
        let mut bot = Bot::new(transport, name, timing);
        let failed = |command: Command| {
            move |error| InitError::Command {
                command: command.name(),
                error,
            }
        };
        let answer = |command: Command| {
            move |error| InitError::Answer {
                command: command.name(),
                error,
            }
        };

        let max_lun = bot.max_lun().map_err(|error| InitError::Command {
            command: "GET MAX LUN",
            error,
        })?;

        let mut buf = [0; INQUIRY_LEN as usize];
        let n = bot
            .command(Command::Inquiry, &mut buf, SENSE_RETRIES)
            .map_err(failed(Command::Inquiry))?;
        let inquiry = Inquiry::parse(&buf[..n]).map_err(answer(Command::Inquiry))?;
        inquiry
            .check_direct_access()
            .map_err(answer(Command::Inquiry))?;

        bot.command(Command::TestUnitReady, &mut [], READY_RETRIES)
            .map_err(failed(Command::TestUnitReady))?;

        let mut buf = [0; CAPACITY_10_LEN as usize];
        let n = bot
            .command(Command::ReadCapacity10, &mut buf, SENSE_RETRIES)
            .map_err(failed(Command::ReadCapacity10))?;
        let capacity =
            match parse_capacity_10(&buf[..n]).map_err(answer(Command::ReadCapacity10))? {
                Capacity10::Known(c) => c,
                Capacity10::AskSixteen => {
                    let mut buf = [0; CAPACITY_16_LEN as usize];
                    let n = bot
                        .command(Command::ReadCapacity16, &mut buf, SENSE_RETRIES)
                        .map_err(failed(Command::ReadCapacity16))?;
                    parse_capacity_16(&buf[..n]).map_err(answer(Command::ReadCapacity16))?
                }
            };

        bot.set_block_size(capacity.block_size());
        bot.set_open();
        eprintln!(
            "{name}: {} {} {}, {} blocks of {} bytes, LUN 0 of {}",
            inquiry.vendor,
            inquiry.product,
            inquiry.revision,
            capacity.blocks(),
            capacity.block_size(),
            u32::from(max_lun) + 1
        );
        Ok(UsbDisk {
            name: name.to_owned(),
            inquiry,
            capacity,
            max_lun,
            // a block above the limit gives 0, which Aligned::new refuses as a geometry
            max_blocks: TRANSFER_LIMIT_BYTES / capacity.block_size(),
            bot: Mutex::new(bot),
        })
    }

    pub fn inquiry(&self) -> &Inquiry {
        &self.inquiry
    }

    pub fn capacity(&self) -> Capacity {
        self.capacity
    }

    /// The highest LUN the device has; only LUN 0 is read (G28).
    pub fn max_lun(&self) -> u8 {
        self.max_lun
    }

    fn lock(&self) -> Result<MutexGuard<'_, Bot<T>>, SourceError> {
        self.bot.lock().map_err(|_| {
            eprintln!("{}: an earlier read panicked; no more reads", self.name);
            SourceError::Io(IoCause::Os(i32::from(Errno::EIO.get())))
        })
    }

    /// @buf's length as a read of whole blocks at @lba inside the disk and the transfer limit.
    fn blocks_of(&self, lba: u64, buf: &[u8]) -> Result<u32, SourceError> {
        let bs = self.capacity.block_size();
        let out_of_range = SourceError::OutOfRange {
            offset: lba.saturating_mul(u64::from(bs)),
            len: buf.len() as u64,
            size: self.capacity.bytes(),
        };
        let blocks = u32::try_from(buf.len() / bs as usize)
            .ok()
            .filter(|&n| n > 0 && n <= self.max_blocks && buf.len().is_multiple_of(bs as usize))
            .ok_or(out_of_range.clone())?;
        let offset = lba.checked_mul(u64::from(bs)).ok_or(out_of_range.clone())?;
        check_range(self.capacity.bytes(), offset, buf.len())?;
        Ok(blocks)
    }
}

impl<T: Transport> BlockRead for UsbDisk<T> {
    fn block_size(&self) -> u32 {
        self.capacity.block_size()
    }

    fn blocks(&self) -> u64 {
        self.capacity.blocks()
    }

    fn max_blocks_per_read(&self) -> u32 {
        self.max_blocks
    }

    fn read_blocks(&self, lba: u64, buf: &mut [u8]) -> Result<(), SourceError> {
        let blocks = self.blocks_of(lba, buf)?;
        let command = Command::read(lba, blocks).map_err(|e| {
            eprintln!("{}: read at LBA {lba}: {e}", self.name);
            SourceError::Io(IoCause::Os(i32::from(Errno::EINVAL.get())))
        })?;
        let mut bot = self.lock()?;
        let done = bot.command(command, buf, SENSE_RETRIES)?;
        if done < buf.len() {
            let err = SourceError::Io(IoCause::Short { done: done as u64 });
            eprintln!(
                "{}: {} of {blocks} blocks at LBA {lba}: {err}",
                self.name,
                command.name()
            );
            return Err(err);
        }
        Ok(())
    }
}
