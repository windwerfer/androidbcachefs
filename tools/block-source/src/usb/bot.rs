// SPDX-License-Identifier: GPL-2.0-only
//! Bulk-Only Transport framing (USB Mass Storage Class Bulk-Only Transport 1.0, section 5): the
//! 31-byte Command Block Wrapper that carries a command out, and the 13-byte Command Status
//! Wrapper that answers it. All fields little-endian. `Bot` runs one command over a `Transport`
//! with the recovery of plan-goal5 section 2.4.

use std::thread;
use std::time::Duration;

use bcachefs_kernel::os::block_source::{IoCause, SourceError};
use bcachefs_kernel::util::errno::Errno;

use super::scsi::{
    ASC_MEDIUM_MAY_HAVE_CHANGED, ASC_NOT_READY, ASCQ_BECOMING_READY, Command, KEY_NOT_READY,
    KEY_UNIT_ATTENTION, SENSE_LEN, Sense,
};
use super::{CodecError, Pipe, TransferError, Transport, exact, field};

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

/// The timeouts and the pause of a `Bot`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Timing {
    /// Each bulk transfer of a command: the CBW, the data, the CSW.
    pub command: Duration,
    /// GET MAX LUN.
    pub max_lun: Duration,
    /// The Bulk-Only Mass Storage Reset.
    pub reset: Duration,
    /// The pause before a command is sent again to a unit that is becoming ready.
    pub not_ready: Duration,
}

impl Timing {
    /// As Linux (docs/agents/choices.md, g5-s2-bot): `SD_TIMEOUT` of `drivers/scsi/sd.h` per
    /// command; the timeouts `drivers/usb/storage/transport.c` gives GET MAX LUN and the reset;
    /// the one-second pause of `sd_spinup_disk` in `drivers/scsi/sd.c`.
    pub const LINUX: Timing = Timing {
        command: Duration::from_secs(30),
        max_lun: Duration::from_secs(10),
        reset: Duration::from_secs(5),
        not_ready: Duration::from_secs(1),
    };
}

/// How a command ended, when it got a valid CSW.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reply {
    /// Status good: the bytes the data stage delivered.
    Passed(usize),
    /// Status failed: REQUEST SENSE says why.
    Failed,
}

/// What failed in one exchange, and what is done about it.
enum Fault {
    /// Gone: sticky, never retried.
    Gone,
    /// Refused by the system: returned as it is.
    Refused,
    /// The exchange is out of step with the device: reset recovery. @0 is the error if the retry
    /// fails too, @1 what went wrong, for the log.
    Lost(SourceError, String),
}

impl Fault {
    /// A failed transfer in @stage.
    fn transfer(e: TransferError, stage: &str) -> Fault {
        match e {
            TransferError::Gone => Fault::Gone,
            TransferError::Refused => Fault::Refused,
            _ => Fault::Lost(e.into(), format!("{stage}: {e}")),
        }
    }

    /// A CBW or CSW that BOT does not allow: @why.
    fn protocol(why: String) -> Fault {
        Fault::Lost(SourceError::Io(IoCause::Os(errno(Errno::EPROTO))), why)
    }
}

fn errno(e: Errno) -> i32 {
    i32::from(e.get())
}

/// What a sense answer asks of the command.
enum SenseAction {
    /// Send it again; after a pause if @0.
    Retry(bool),
    /// The medium may have changed under an open disk.
    Gone,
    /// The command failed.
    Fail,
}

/// The command and status exchange with one LUN of one device over @T, serialized by its owner.
/// Once the device is gone or a reset recovery failed, every command fails at once with that
/// error (plan-goal5 section 2.4).
pub struct Bot<T> {
    transport: T,
    name: String,
    timing: Timing,
    lun: u8,
    block_size: u32,
    tag: u32,
    open: bool,
    failed: Option<SourceError>,
}

impl<T: Transport> Bot<T> {
    /// @transport to the device named @name in messages, LUN 0, blocks of 512 bytes until
    /// `set_block_size`.
    pub fn new(transport: T, name: &str, timing: Timing) -> Bot<T> {
        Bot {
            transport,
            name: name.to_owned(),
            timing,
            lun: 0,
            block_size: 512,
            tag: 0,
            open: false,
            failed: None,
        }
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// The block length reads are counted in, from the capacity.
    pub fn set_block_size(&mut self, block_size: u32) {
        self.block_size = block_size;
    }

    /// From now on the disk's contents are in use: a medium change is `Gone`.
    pub fn set_open(&mut self) {
        self.open = true;
    }

    /// GET MAX LUN: the highest LUN, 0 when the device stalls it (BOT 3.2) or gives nothing
    /// usable, as Linux's usb-storage takes it.
    pub fn max_lun(&mut self) -> Result<u8, SourceError> {
        self.check()?;
        match self.transport.get_max_lun(self.timing.max_lun) {
            Ok(Some(lun)) if lun <= MAX_LUN => Ok(lun),
            Ok(Some(lun)) => {
                eprintln!(
                    "{}: GET MAX LUN: {lun} is above {MAX_LUN}, taken as 0",
                    self.name
                );
                Ok(0)
            }
            Ok(None) | Err(TransferError::Stall) => Ok(0),
            Err(TransferError::Gone) => Err(self.fail(SourceError::Gone, "GET MAX LUN")),
            Err(TransferError::Refused) => Err(SourceError::Refused),
            Err(e) => {
                eprintln!("{}: GET MAX LUN: {e}, taken as 0", self.name);
                Ok(0)
            }
        }
    }

    /// @command with @data for its data stage, sent again up to @retries times while the sense
    /// says the unit is becoming ready or reports a unit attention that changes nothing read
    /// yet. The bytes the data stage delivered.
    pub fn command(
        &mut self,
        command: Command,
        data: &mut [u8],
        retries: u32,
    ) -> Result<usize, SourceError> {
        let mut left = retries;
        loop {
            if let Reply::Passed(n) = self.transact(command, data)? {
                return Ok(n);
            }
            let sense = self.request_sense(command)?;
            let wait = match self.action(&sense) {
                SenseAction::Gone => {
                    let why = format!("{}: the medium may have changed", command.name());
                    return Err(self.fail(SourceError::Gone, &why));
                }
                SenseAction::Retry(wait) if left > 0 => wait,
                SenseAction::Retry(_) | SenseAction::Fail => {
                    let err = SourceError::Io(sense.into());
                    eprintln!("{}: {}: {err}", self.name, command.name());
                    return Err(err);
                }
            };
            left -= 1;
            eprintln!(
                "{}: {}: {}, sent again ({left} more at most)",
                self.name,
                command.name(),
                IoCause::from(sense)
            );
            if wait {
                thread::sleep(self.timing.not_ready);
            }
        }
    }

    fn action(&self, sense: &Sense) -> SenseAction {
        match (sense.key, sense.asc, sense.ascq) {
            (KEY_UNIT_ATTENTION, ASC_MEDIUM_MAY_HAVE_CHANGED, _) if self.open => SenseAction::Gone,
            (KEY_UNIT_ATTENTION, _, _) => SenseAction::Retry(false),
            (KEY_NOT_READY, ASC_NOT_READY, ASCQ_BECOMING_READY) => SenseAction::Retry(true),
            _ => SenseAction::Fail,
        }
    }

    /// REQUEST SENSE after @command failed.
    fn request_sense(&mut self, command: Command) -> Result<Sense, SourceError> {
        let mut buf = [0; SENSE_LEN as usize];
        let unknown = SourceError::Io(IoCause::Os(errno(Errno::EIO)));
        match self.transact(Command::RequestSense, &mut buf)? {
            Reply::Passed(n) => Sense::parse(&buf[..n]).map_err(|e| {
                eprintln!("{}: {} failed: {e}", self.name, command.name());
                unknown
            }),
            Reply::Failed => {
                eprintln!(
                    "{}: {} failed, and REQUEST SENSE failed too",
                    self.name,
                    command.name()
                );
                Err(unknown)
            }
        }
    }

    /// One command: CBW, data stage into @data, CSW; once more after a reset recovery if the
    /// exchange lost step with the device.
    pub fn transact(&mut self, command: Command, data: &mut [u8]) -> Result<Reply, SourceError> {
        self.check()?;
        let mut retried = false;
        loop {
            self.tag = self.tag.wrapping_add(1);
            let cbw = Cbw::new(self.tag, self.lun, command, self.block_size)
                .map_err(|e| self.refuse(command, &e))?;
            let Some(stage) = data.get_mut(..cbw.data_len() as usize) else {
                let e = CodecError::Short {
                    what: "data stage buffer",
                    needed: cbw.data_len() as usize,
                    got: data.len(),
                };
                return Err(self.refuse(command, &e));
            };
            let (err, why) = match self.exchange(&cbw, stage) {
                Ok(reply) => return Ok(reply),
                Err(Fault::Gone) => {
                    return Err(self.fail(SourceError::Gone, command.name()));
                }
                Err(Fault::Refused) => {
                    eprintln!("{}: {}: access refused", self.name, command.name());
                    return Err(SourceError::Refused);
                }
                Err(Fault::Lost(err, why)) => (err, why),
            };
            eprintln!("{}: {}: {why}; reset recovery", self.name, command.name());
            self.reset_recovery()?;
            if retried {
                eprintln!("{}: {}: failed again: {err}", self.name, command.name());
                return Err(err);
            }
            retried = true;
            eprintln!("{}: {}: sent once more", self.name, command.name());
        }
    }

    fn exchange(&mut self, cbw: &Cbw, data: &mut [u8]) -> Result<Reply, Fault> {
        let timeout = self.timing.command;
        let sent = self
            .transport
            .bulk_out(&cbw.encode(), timeout)
            .map_err(|e| Fault::transfer(e, "CBW"))?;
        if sent != CBW_LEN {
            return Err(Fault::protocol(format!(
                "CBW: {sent} of {CBW_LEN} bytes sent"
            )));
        }
        let mut delivered = 0;
        if !data.is_empty() {
            match self.transport.bulk_in(data, timeout) {
                Ok(n) => delivered = n.min(data.len()),
                Err(TransferError::Stall) => self.clear_in("data")?,
                Err(e) => return Err(Fault::transfer(e, "data")),
            }
        }
        let csw = self.read_csw(cbw)?;
        match csw.status {
            CswStatus::Passed => Ok(Reply::Passed(delivered)),
            CswStatus::Failed => Ok(Reply::Failed),
            CswStatus::PhaseError => Err(Fault::protocol("CSW: phase error".to_owned())),
        }
    }

    /// The CSW answering @cbw; after a stall, the halt cleared and one more try (BOT 5.3.3).
    fn read_csw(&mut self, cbw: &Cbw) -> Result<Csw, Fault> {
        let timeout = self.timing.command;
        let mut buf = [0; CSW_LEN];
        let n = match self.transport.bulk_in(&mut buf, timeout) {
            Err(TransferError::Stall) => {
                self.clear_in("CSW")?;
                self.transport.bulk_in(&mut buf, timeout)
            }
            other => other,
        }
        .map_err(|e| Fault::transfer(e, "CSW"))?;
        Csw::decode(&buf[..n.min(CSW_LEN)], cbw).map_err(|e| Fault::protocol(e.to_string()))
    }

    /// A stall on bulk IN in @stage, cleared.
    fn clear_in(&mut self, stage: &str) -> Result<(), Fault> {
        eprintln!("{}: stall on {stage}, halt cleared", self.name);
        self.transport
            .clear_halt(Pipe::In)
            .map_err(|e| Fault::transfer(e, "clear halt"))
    }

    /// BOT 5.3.4: the class reset, then the halts on bulk IN and bulk OUT cleared. A failure is
    /// sticky: the device's state is not known any more.
    fn reset_recovery(&mut self) -> Result<(), SourceError> {
        let done = self
            .transport
            .reset(self.timing.reset)
            .and_then(|()| self.transport.clear_halt(Pipe::In))
            .and_then(|()| self.transport.clear_halt(Pipe::Out));
        match done {
            Ok(()) => Ok(()),
            Err(TransferError::Gone) => Err(self.fail(SourceError::Gone, "reset recovery")),
            Err(e) => {
                let err = SourceError::Io(IoCause::Os(e.errno()));
                Err(self.fail(err, &format!("reset recovery failed: {e}")))
            }
        }
    }

    /// @err, from now on the answer to every command; said once with @why.
    fn fail(&mut self, err: SourceError, why: &str) -> SourceError {
        eprintln!("{}: {why}: {err}; every later read fails", self.name);
        self.failed = Some(err.clone());
        err
    }

    fn check(&self) -> Result<(), SourceError> {
        match &self.failed {
            Some(err) => Err(err.clone()),
            None => Ok(()),
        }
    }

    /// @command that cannot be sent as asked (@e): a caller's range, never the device's fault.
    fn refuse(&self, command: Command, e: &CodecError) -> SourceError {
        eprintln!("{}: {}: not sent: {e}", self.name, command.name());
        SourceError::Io(IoCause::Os(errno(Errno::EINVAL)))
    }
}
