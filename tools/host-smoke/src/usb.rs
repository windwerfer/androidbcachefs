// SPDX-License-Identifier: GPL-2.0-only
//! The image as a USB stick (plan-goal5 S3): served by `UsbSim` (tools/usb-sim), read by
//! `UsbDisk` over SCSI and Bulk-Only Transport, as the engine's source `Aligned<UsbDisk<UsbSim>>`;
//! with the device gone mid-walk or a schedule of faults it recovers from, and a summary of the
//! device's log for scripts/host-smoke.sh.

use std::collections::BTreeSet;
use std::path::Path;

use abfs_block_source::usb::disk::UsbDisk;
use abfs_block_source::usb::scsi::{Command, OP_READ_10};
use abfs_smoke_walk::Result;
use abfs_usb_sim::{Event, Fault, POWER_ON, SimHandle, UsbSim, When};
use bcachefs_kernel::os::block_source::Aligned;

/// The device's name in messages.
const NAME: &str = "usb:sim";

/// What goes wrong on the simulated stick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UsbFault {
    /// Unplugged as READ(10) number @0 (from 0) arrives.
    GoneAfter(u64),
    /// `RECOVER`: each fault a read recovers from.
    Recover,
}

/// The faults of `UsbFault::Recover`, each on the READ(10) of that number (from 0, counting the
/// retries): CSW stalls cleared by a clear halt, one twice (a reset recovery), an invalid CSW, a
/// phase error and a timeout (reset recoveries), a unit attention (a retry). Early in the walk,
/// so a walk of any test image meets all of them.
const RECOVER: [(u64, Fault); 7] = [
    (3, Fault::StallCsw(1)),
    (6, Fault::StallCsw(2)),
    (9, Fault::BadSignature),
    (12, Fault::BadTag),
    (15, Fault::PhaseError),
    (18, Fault::Timeout),
    (21, Fault::Sense(POWER_ON)),
];

/// The image file @image as a stick of @block_size-byte blocks, opened, with @fault scheduled.
pub fn open(
    image: &Path,
    block_size: u32,
    fault: Option<UsbFault>,
) -> Result<(Aligned<UsbDisk<UsbSim>>, SimHandle)> {
    let sim = UsbSim::open(image, block_size).map_err(|e| e.to_string())?;
    let handle = sim.handle();
    let disk = UsbDisk::open(sim, NAME).map_err(|e| format!("{NAME}: {e}"))?;
    match fault {
        None => {}
        Some(UsbFault::GoneAfter(n)) => handle.schedule(When::Op(OP_READ_10, n), Fault::Gone),
        Some(UsbFault::Recover) => {
            for (n, f) in RECOVER {
                handle.schedule(When::Op(OP_READ_10, n), f);
            }
        }
    }
    let source = Aligned::new(disk).map_err(|e| format!("{NAME}: {e}"))?;
    Ok((source, handle))
}

/// What the device saw, as one line: `# usb: C commands, R reads, opcodes 0x.. ..., refused N,
/// resets N, clear halts N`, and `, gone` if it was unplugged.
pub fn summary(handle: &SimHandle) -> String {
    let events = handle.events();
    let commands: Vec<Command> = handle.commands();
    let reads = commands
        .iter()
        .filter(|c| matches!(c, Command::Read10 { .. } | Command::Read16 { .. }))
        .count();
    let opcodes: BTreeSet<u8> = commands.iter().map(Command::opcode).collect();
    let opcodes: Vec<String> = opcodes.iter().map(|op| format!("{op:#04x}")).collect();
    let refused = events
        .iter()
        .filter(|e| matches!(e, Event::Refused(_) | Event::OutOfStep))
        .count();
    let resets = handle.count(&Event::Reset);
    let halts = events
        .iter()
        .filter(|e| matches!(e, Event::ClearHalt(_)))
        .count();
    format!(
        "# usb: {} commands, {reads} reads, opcodes {}, refused {refused}, resets {resets}, \
         clear halts {halts}{}",
        commands.len(),
        opcodes.join(" "),
        if handle.gone() { ", gone" } else { "" }
    )
}

/// An error if a fault of the schedule never fired: the walk was too short to show it.
pub fn check_fired(handle: &SimHandle) -> Result<()> {
    match handle.unfired() {
        0 => Ok(()),
        n => Err(format!(
            "{NAME}: {n} scheduled fault(s) never fired: the walk read too little"
        )),
    }
}
