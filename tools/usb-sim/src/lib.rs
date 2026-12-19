// SPDX-License-Identifier: GPL-2.0-only
//! `UsbSim`: a USB mass-storage device in software, SCSI over Bulk-Only Transport, for the host
//! tests of `UsbDisk` (plan-goal5 section 3.1). It serves an image (in memory or a file opened
//! read-only) in blocks of 512 or 4096 bytes, takes only CBWs that `Cbw::decode` takes (the
//! allow-list), logs every command and control request, and injects the faults of plan-goal5
//! section 2.4 on a schedule. Test equipment: never linked into the app.

use std::fmt;
use std::fs::File;
use std::io;
use std::os::unix::fs::FileExt;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use abfs_block_source::usb::bot::{CSW_LEN, Cbw, Csw, CswStatus};
use abfs_block_source::usb::descriptors::{CLASS_MASS_STORAGE, PROTOCOL_BOT, SUBCLASS_SCSI};
use abfs_block_source::usb::scsi::{
    CAPACITY_10_LEN, CAPACITY_16_LEN, Command, INQUIRY_LEN, KEY_UNIT_ATTENTION, SENSE_LEN,
};
use abfs_block_source::usb::{CodecError, Pipe, TransferError, Transport};

/// The bulk endpoints of `descriptors()`, and their packet size (high speed).
pub const BULK_IN: u8 = 0x81;
pub const BULK_OUT: u8 = 0x02;
const PACKET: u16 = 512;

/// Sense the simulated device gives on its own: a read error, a read past the end, a LUN it
/// does not have, and the CSW status a failed command gets with it.
pub const MEDIUM_ERROR: Sense = Sense::new(0x3, 0x11, 0x00);
pub const LBA_OUT_OF_RANGE: Sense = Sense::new(0x5, 0x21, 0x00);
pub const LUN_NOT_SUPPORTED: Sense = Sense::new(0x5, 0x25, 0x00);
/// Unit attentions: power on or reset (0x29), medium may have changed (0x28).
pub const POWER_ON: Sense = Sense::new(KEY_UNIT_ATTENTION, 0x29, 0x00);
pub const MEDIUM_CHANGED: Sense = Sense::new(KEY_UNIT_ATTENTION, 0x28, 0x00);
/// NOT READY, logical unit is in process of becoming ready.
pub const BECOMING_READY: Sense = Sense::new(0x2, 0x04, 0x01);

/// What the device puts in its sense data.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sense {
    pub key: u8,
    pub asc: u8,
    pub ascq: u8,
}

impl Sense {
    pub const fn new(key: u8, asc: u8, ascq: u8) -> Sense {
        Sense { key, asc, ascq }
    }

    /// Fixed-format sense data, current error.
    fn fixed(&self) -> Vec<u8> {
        let mut b = vec![0; usize::from(SENSE_LEN)];
        b[0] = 0x70;
        b[2] = self.key;
        b[7] = SENSE_LEN - 8;
        b[12] = self.asc;
        b[13] = self.ascq;
        b
    }
}

/// A fault the device shows for one command (plan-goal5 section 2.4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fault {
    /// The data stage stalls; the CSW says failed, with the sense of a `Sense` fault on the same
    /// command or else `MEDIUM_ERROR`.
    StallData,
    /// The CSW read stalls this many times before the CSW is sent.
    StallCsw(u32),
    /// The CSW's signature is wrong.
    BadSignature,
    /// The CSW's tag answers another CBW.
    BadTag,
    /// The CSW's status is 2, phase error.
    PhaseError,
    /// Only this many bytes of the data stage; the CSW says all were sent (a residue lie).
    Short(usize),
    /// All the data; the CSW says this many bytes were not sent (a residue lie).
    Residue(u32),
    /// The next bulk IN of the command (its data, or its CSW if it has none) never answers.
    Timeout,
    /// The command fails; REQUEST SENSE then gives this.
    Sense(Sense),
    /// These bytes instead of the true answer, cut to the length asked; the CSW good, its residue
    /// true: a capacity lie, another device type, a short INQUIRY.
    Data(Vec<u8>),
    /// The device is unplugged as the CBW arrives: every transfer from then on is `Gone`.
    Gone,
    /// Every Bulk-Only Mass Storage Reset from then on stalls.
    ResetFails,
}

/// When a scheduled fault fires: once, on the first command that matches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum When {
    /// The CBW of this number, of any command, counting valid CBWs from 0.
    Cbw(u64),
    /// The command of this number with this opcode, counting from 0.
    Op(u8, u64),
}

/// What the device saw, in order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Command(Command),
    /// A CBW the device refused (a command off the allow-list, a bad field): both pipes stall
    /// until a reset (BOT 6.6.1).
    Refused(CodecError),
    /// Bytes on bulk OUT while a command's data or CSW was still to be read: refused as `Refused`.
    OutOfStep,
    GetMaxLun,
    ClearHalt(Pipe),
    Reset,
}

/// Why a simulated device could not be made.
#[derive(Debug)]
pub enum SimError {
    Io(io::Error),
    /// An image of @len bytes is not whole blocks of @block_size, or is empty.
    Geometry {
        len: u64,
        block_size: u32,
    },
}

impl fmt::Display for SimError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SimError::Io(e) => write!(f, "usb-sim: {e}"),
            SimError::Geometry { len, block_size } => write!(
                f,
                "usb-sim: {len} bytes are not a whole number of {block_size}-byte blocks"
            ),
        }
    }
}

impl std::error::Error for SimError {}

enum Medium {
    Memory(Vec<u8>),
    File(File),
}

impl Medium {
    fn read(&self, offset: u64, buf: &mut [u8]) -> io::Result<()> {
        match self {
            Medium::Memory(bytes) => {
                let range = usize::try_from(offset)
                    .ok()
                    .and_then(|start| Some(start..start.checked_add(buf.len())?))
                    .and_then(|range| bytes.get(range))
                    .ok_or(io::ErrorKind::UnexpectedEof)?;
                buf.copy_from_slice(range);
                Ok(())
            }
            Medium::File(file) => file.read_exact_at(buf, offset),
        }
    }
}

/// Where the device is in the BOT exchange.
enum Stage {
    /// Waiting for a CBW.
    Command,
    /// The data stage of a command, then its CSW.
    Data {
        data: Vec<u8>,
        stall: bool,
        csw: Pending,
    },
    Status(Pending),
}

/// A CSW not yet sent, and the faults on its way.
struct Pending {
    csw: [u8; CSW_LEN],
    stalls: u32,
    timeout: bool,
}

struct Device {
    medium: Medium,
    block_size: u32,
    blocks: u64,
    max_lun: Result<Option<u8>, TransferError>,
    stage: Stage,
    halted_in: bool,
    halted_out: bool,
    /// An invalid CBW came: the halts hold until a reset (BOT 6.6.1).
    needs_reset: bool,
    gone: bool,
    reset_fails: bool,
    sense: Option<Sense>,
    schedule: Vec<(When, Fault)>,
    cbws: u64,
    ops: [u64; 256],
    events: Vec<Event>,
}

/// The device, as the `Transport` a `UsbDisk` is opened on.
pub struct UsbSim {
    device: Arc<Mutex<Device>>,
}

/// The test's side of a `UsbSim` that a `UsbDisk` owns: the schedule and the log.
#[derive(Clone)]
pub struct SimHandle {
    device: Arc<Mutex<Device>>,
}

/// The device's state. A panic while it was held already fails the test that panicked; the
/// state is taken as it is.
fn lock(device: &Mutex<Device>) -> MutexGuard<'_, Device> {
    device.lock().unwrap_or_else(PoisonError::into_inner)
}

impl UsbSim {
    /// A device serving @image in blocks of @block_size bytes.
    pub fn new(image: Vec<u8>, block_size: u32) -> Result<UsbSim, SimError> {
        let len = image.len() as u64;
        UsbSim::with(Medium::Memory(image), len, block_size)
    }

    /// A device serving the file at @path, opened read-only, in blocks of @block_size bytes.
    pub fn open(path: &Path, block_size: u32) -> Result<UsbSim, SimError> {
        let file = File::open(path).map_err(SimError::Io)?;
        let len = file.metadata().map_err(SimError::Io)?.len();
        UsbSim::with(Medium::File(file), len, block_size)
    }

    fn with(medium: Medium, len: u64, block_size: u32) -> Result<UsbSim, SimError> {
        let bs = u64::from(block_size);
        if bs == 0 || len == 0 || !len.is_multiple_of(bs) {
            return Err(SimError::Geometry { len, block_size });
        }
        let device = Device {
            medium,
            block_size,
            blocks: len / bs,
            max_lun: Ok(Some(0)),
            stage: Stage::Command,
            halted_in: false,
            halted_out: false,
            needs_reset: false,
            gone: false,
            reset_fails: false,
            sense: None,
            schedule: Vec::new(),
            cbws: 0,
            ops: [0; 256],
            events: Vec::new(),
        };
        Ok(UsbSim {
            device: Arc::new(Mutex::new(device)),
        })
    }

    pub fn handle(&self) -> SimHandle {
        SimHandle {
            device: Arc::clone(&self.device),
        }
    }
}

impl SimHandle {
    /// @fault on the command @when names.
    pub fn schedule(&self, when: When, fault: Fault) {
        lock(&self.device).schedule.push((when, fault));
    }

    /// The answer to GET MAX LUN: a byte, no data, or a failed transfer.
    pub fn set_max_lun(&self, answer: Result<Option<u8>, TransferError>) {
        lock(&self.device).max_lun = answer;
    }

    pub fn events(&self) -> Vec<Event> {
        lock(&self.device).events.clone()
    }

    /// The commands of the log, in order.
    pub fn commands(&self) -> Vec<Command> {
        let device = lock(&self.device);
        let commands = device.events.iter().filter_map(|e| match e {
            Event::Command(c) => Some(*c),
            _ => None,
        });
        commands.collect()
    }

    pub fn count(&self, event: &Event) -> usize {
        lock(&self.device)
            .events
            .iter()
            .filter(|e| *e == event)
            .count()
    }

    /// The scheduled faults that have not fired yet.
    pub fn unfired(&self) -> usize {
        lock(&self.device).schedule.len()
    }

    /// Whether the device is unplugged (a `Fault::Gone` fired).
    pub fn gone(&self) -> bool {
        lock(&self.device).gone
    }
}

/// A stick's raw descriptors as usbfs returns them: the device descriptor, one configuration
/// with one Bulk-Only SCSI interface and its two bulk endpoints.
pub fn descriptors() -> Vec<u8> {
    let packet = PACKET.to_le_bytes();
    let mut d = vec![18, 0x01, 0x00, 0x02, 0, 0, 0, 64];
    d.extend_from_slice(&[0, 0, 0, 0, 0, 1, 1, 2, 3, 1]);
    let total: u16 = 9 + 9 + 7 + 7;
    let total = total.to_le_bytes();
    d.extend_from_slice(&[9, 0x02, total[0], total[1], 1, 1, 0, 0x80, 50]);
    d.extend_from_slice(&[
        9,
        0x04,
        0,
        0,
        2,
        CLASS_MASS_STORAGE,
        SUBCLASS_SCSI,
        PROTOCOL_BOT,
        0,
    ]);
    d.extend_from_slice(&[7, 0x05, BULK_IN, 0x02, packet[0], packet[1], 0]);
    d.extend_from_slice(&[7, 0x05, BULK_OUT, 0x02, packet[0], packet[1], 0]);
    d
}

impl Device {
    /// The scheduled faults for the command of number @cbw and opcode @op, taken off the
    /// schedule.
    fn faults(&mut self, cbw: u64, op: u8, nth: u64) -> Vec<Fault> {
        let mut due = Vec::new();
        self.schedule.retain(|(when, fault)| {
            let fires = match *when {
                When::Cbw(n) => n == cbw,
                When::Op(o, n) => o == op && n == nth,
            };
            if fires {
                due.push(fault.clone());
            }
            !fires
        });
        due
    }

    fn command(&mut self, cbw: &Cbw) -> Result<(), TransferError> {
        let command = cbw.command();
        self.events.push(Event::Command(command));
        let op = usize::from(command.opcode());
        let faults = self.faults(self.cbws, command.opcode(), self.ops[op]);
        self.cbws += 1;
        self.ops[op] += 1;
        if faults.contains(&Fault::Gone) {
            self.gone = true;
            return Err(TransferError::Gone);
        }
        if faults.contains(&Fault::ResetFails) {
            self.reset_fails = true;
        }

        let sense = self.sense.take();
        let (mut data, mut failed) = match self.answer(cbw, sense) {
            Ok(data) => (data, None),
            Err(s) => (Vec::new(), Some(s)),
        };
        let asked = cbw.data_len() as usize;
        data.truncate(asked);
        let mut residue = None;
        let mut stall = false;
        let mut status = CswStatus::Passed;
        let mut tag = cbw.tag();
        let mut signature_ok = true;
        let mut pending = Pending {
            csw: [0; CSW_LEN],
            stalls: 0,
            timeout: false,
        };
        for fault in &faults {
            match fault {
                Fault::StallData => stall = true,
                Fault::StallCsw(n) => pending.stalls = *n,
                Fault::BadSignature => signature_ok = false,
                Fault::BadTag => tag = tag.wrapping_add(1),
                Fault::PhaseError => status = CswStatus::PhaseError,
                Fault::Short(n) => {
                    data.truncate(*n);
                    residue = Some(0);
                }
                Fault::Residue(r) => residue = Some(*r),
                Fault::Timeout => pending.timeout = true,
                Fault::Sense(s) => failed = Some(*s),
                Fault::Data(bytes) => {
                    data = bytes.clone();
                    data.truncate(asked);
                }
                Fault::Gone | Fault::ResetFails => {}
            }
        }
        if stall {
            failed = Some(failed.unwrap_or(MEDIUM_ERROR));
            data.clear();
        }
        if let Some(s) = failed {
            self.sense = Some(s);
            data.clear();
            if status == CswStatus::Passed {
                status = CswStatus::Failed;
            }
        }
        let residue = residue.unwrap_or((asked - data.len()) as u32);
        pending.csw = Csw {
            tag,
            residue,
            status,
        }
        .encode();
        if !signature_ok {
            pending.csw[0] ^= 0xFF;
        }
        self.stage = if asked == 0 {
            Stage::Status(pending)
        } else {
            Stage::Data {
                data,
                stall,
                csw: pending,
            }
        };
        Ok(())
    }

    /// The data a command answers with, or the sense it fails with. @sense is what REQUEST
    /// SENSE reports: the last command's.
    fn answer(&self, cbw: &Cbw, sense: Option<Sense>) -> Result<Vec<u8>, Sense> {
        let command = cbw.command();
        if command == Command::RequestSense {
            return Ok(sense.unwrap_or(Sense::new(0, 0, 0)).fixed());
        }
        if self.max_lun.ok().flatten().unwrap_or(0) < cbw.lun() {
            return Err(LUN_NOT_SUPPORTED);
        }
        let bs = self.block_size;
        let last = self.blocks - 1;
        match command {
            Command::TestUnitReady | Command::RequestSense => Ok(Vec::new()),
            Command::Inquiry => {
                let mut b = vec![0; usize::from(INQUIRY_LEN)];
                b[1] = 0x80;
                b[2] = 0x06;
                b[3] = 0x02;
                b[4] = (INQUIRY_LEN - 5) as u8;
                b[8..16].copy_from_slice(b"ABFS    ");
                b[16..32].copy_from_slice(b"usb-sim         ");
                b[32..36].copy_from_slice(b"0001");
                Ok(b)
            }
            Command::ReadCapacity10 => {
                let mut b = vec![0; CAPACITY_10_LEN as usize];
                let last = u32::try_from(last).unwrap_or(u32::MAX);
                b[0..4].copy_from_slice(&last.to_be_bytes());
                b[4..8].copy_from_slice(&bs.to_be_bytes());
                Ok(b)
            }
            Command::ReadCapacity16 => {
                let mut b = vec![0; CAPACITY_16_LEN as usize];
                b[0..8].copy_from_slice(&last.to_be_bytes());
                b[8..12].copy_from_slice(&bs.to_be_bytes());
                Ok(b)
            }
            Command::Read10 { lba, blocks } => self.read(u64::from(lba), u32::from(blocks)),
            Command::Read16 { lba, blocks } => self.read(lba, blocks),
        }
    }

    fn read(&self, lba: u64, blocks: u32) -> Result<Vec<u8>, Sense> {
        if lba
            .checked_add(u64::from(blocks))
            .is_none_or(|end| end > self.blocks)
        {
            return Err(LBA_OUT_OF_RANGE);
        }
        let len = u64::from(blocks) * u64::from(self.block_size);
        let mut data = vec![0; usize::try_from(len).map_err(|_| LBA_OUT_OF_RANGE)?];
        self.medium
            .read(lba * u64::from(self.block_size), &mut data)
            .map_err(|_| MEDIUM_ERROR)?;
        Ok(data)
    }
}

impl Transport for UsbSim {
    fn bulk_in(&mut self, buf: &mut [u8], _timeout: Duration) -> Result<usize, TransferError> {
        let mut d = lock(&self.device);
        if d.gone {
            return Err(TransferError::Gone);
        }
        if d.halted_in {
            return Err(TransferError::Stall);
        }
        match std::mem::replace(&mut d.stage, Stage::Command) {
            Stage::Command => Err(TransferError::Timeout),
            Stage::Data { csw, .. } if csw.timeout => {
                d.stage = Stage::Status(csw);
                Err(TransferError::Timeout)
            }
            Stage::Data {
                stall: true, csw, ..
            } => {
                d.halted_in = true;
                d.stage = Stage::Status(csw);
                Err(TransferError::Stall)
            }
            Stage::Data { data, csw, .. } => {
                let n = data.len().min(buf.len());
                buf[..n].copy_from_slice(&data[..n]);
                d.stage = Stage::Status(csw);
                Ok(n)
            }
            Stage::Status(mut csw) if csw.timeout || csw.stalls > 0 => {
                let err = if csw.timeout {
                    TransferError::Timeout
                } else {
                    csw.stalls -= 1;
                    d.halted_in = true;
                    TransferError::Stall
                };
                d.stage = Stage::Status(csw);
                Err(err)
            }
            Stage::Status(csw) => {
                let n = CSW_LEN.min(buf.len());
                buf[..n].copy_from_slice(&csw.csw[..n]);
                Ok(n)
            }
        }
    }

    fn bulk_out(&mut self, data: &[u8], _timeout: Duration) -> Result<usize, TransferError> {
        let mut d = lock(&self.device);
        if d.gone {
            return Err(TransferError::Gone);
        }
        if d.halted_out {
            return Err(TransferError::Stall);
        }
        let refused = if !matches!(d.stage, Stage::Command) {
            Event::OutOfStep
        } else {
            match Cbw::decode(data) {
                Ok(cbw) => return d.command(&cbw).map(|()| data.len()),
                Err(e) => Event::Refused(e),
            }
        };
        d.events.push(refused);
        d.halted_in = true;
        d.halted_out = true;
        d.needs_reset = true;
        Ok(data.len())
    }

    fn clear_halt(&mut self, pipe: Pipe) -> Result<(), TransferError> {
        let mut d = lock(&self.device);
        if d.gone {
            return Err(TransferError::Gone);
        }
        d.events.push(Event::ClearHalt(pipe));
        if !d.needs_reset {
            match pipe {
                Pipe::In => d.halted_in = false,
                Pipe::Out => d.halted_out = false,
            }
        }
        Ok(())
    }

    fn reset(&mut self, _timeout: Duration) -> Result<(), TransferError> {
        let mut d = lock(&self.device);
        if d.gone {
            return Err(TransferError::Gone);
        }
        d.events.push(Event::Reset);
        if d.reset_fails {
            return Err(TransferError::Stall);
        }
        d.stage = Stage::Command;
        d.needs_reset = false;
        Ok(())
    }

    fn get_max_lun(&mut self, _timeout: Duration) -> Result<Option<u8>, TransferError> {
        let mut d = lock(&self.device);
        if d.gone {
            return Err(TransferError::Gone);
        }
        d.events.push(Event::GetMaxLun);
        d.max_lun
    }
}

#[cfg(test)]
mod tests;
