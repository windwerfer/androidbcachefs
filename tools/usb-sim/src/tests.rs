// SPDX-License-Identifier: GPL-2.0-only
//! `UsbDisk<UsbSim>` against every row of plan-goal5 section 2.4, its init sequence, and the sim.

use super::*;

use abfs_block_source::usb::bot::{CBW_LEN, CBW_SIGNATURE, Timing};
use abfs_block_source::usb::descriptors::find_bot;
use abfs_block_source::usb::disk::{
    InitError, READY_RETRIES, SENSE_RETRIES, TRANSFER_LIMIT_BYTES, UsbDisk,
};
use abfs_block_source::usb::scsi::{
    OP_INQUIRY, OP_READ_10, OP_READ_16, OP_READ_CAPACITY_10, OP_REQUEST_SENSE,
    OP_SERVICE_ACTION_IN_16, OP_TEST_UNIT_READY,
};
use bcachefs_kernel::os::block_source::{Aligned, BlockRead, BlockSource, IoCause, SourceError};
use bcachefs_kernel::util::errno::Errno;

const BLOCK: u32 = 512;
const BLOCK_4K: u32 = 4096;
const BLOCKS: u64 = 1000;
/// Linux's timing without the pause for a unit becoming ready.
const FAST: Timing = Timing {
    not_ready: Duration::ZERO,
    ..Timing::LINUX
};

fn byte(pos: u64) -> u8 {
    (pos % 251) as u8
}

fn image(len: u64) -> Vec<u8> {
    (0..len).map(byte).collect()
}

fn new_sim(blocks: u64, block_size: u32) -> (UsbSim, SimHandle) {
    let sim = UsbSim::new(image(blocks * u64::from(block_size)), block_size).unwrap();
    let handle = sim.handle();
    (sim, handle)
}

fn open(sim: UsbSim) -> Result<UsbDisk<UsbSim>, InitError> {
    UsbDisk::open_with(sim, "usb:sim", FAST)
}

/// A disk of `BLOCKS` blocks of @block_size, opened, and the faults of @faults scheduled after
/// the open.
fn open_disk(block_size: u32, faults: &[(When, Fault)]) -> (UsbDisk<UsbSim>, SimHandle) {
    let (sim, handle) = new_sim(BLOCKS, block_size);
    let disk = open(sim).unwrap();
    for (when, fault) in faults {
        handle.schedule(*when, fault.clone());
    }
    (disk, handle)
}

/// @blocks blocks at @lba, checked against the image when the read succeeds.
fn read(disk: &UsbDisk<UsbSim>, lba: u64, blocks: u64) -> Result<(), SourceError> {
    let bs = u64::from(disk.block_size());
    let mut buf = vec![0xAA; (blocks * bs) as usize];
    disk.read_blocks(lba, &mut buf)?;
    for (i, b) in buf.iter().enumerate() {
        assert_eq!(*b, byte(lba * bs + i as u64), "byte {i} of LBA {lba}");
    }
    Ok(())
}

fn ops(handle: &SimHandle, op: u8) -> usize {
    handle
        .commands()
        .iter()
        .filter(|c| c.opcode() == op)
        .count()
}

fn resets(handle: &SimHandle) -> usize {
    handle.count(&Event::Reset)
}

fn read10(n: u64) -> When {
    When::Op(OP_READ_10, n)
}

fn sense(s: Sense) -> SourceError {
    SourceError::Io(IoCause::Sense {
        key: s.key,
        asc: s.asc,
        ascq: s.ascq,
    })
}

fn os(e: Errno) -> SourceError {
    SourceError::Io(IoCause::Os(i32::from(e.get())))
}

#[test]
fn usb_sim_descriptors_found() {
    let bot = find_bot(&descriptors()).unwrap();
    assert_eq!(
        (bot.configuration, bot.interface, bot.alt_setting),
        (1, 0, 0)
    );
    assert_eq!(bot.bulk_in.address, BULK_IN);
    assert_eq!(bot.bulk_out.address, BULK_OUT);
}

#[test]
fn usb_disk_init_sequence() {
    let (sim, handle) = new_sim(BLOCKS, BLOCK);
    let disk = open(sim).unwrap();
    assert_eq!(
        handle.events(),
        [
            Event::GetMaxLun,
            Event::Command(Command::Inquiry),
            Event::Command(Command::TestUnitReady),
            Event::Command(Command::ReadCapacity10),
        ]
    );
    assert_eq!(disk.blocks(), BLOCKS);
    assert_eq!(disk.block_size(), BLOCK);
    assert_eq!(disk.max_blocks_per_read(), 240);
    assert_eq!(disk.max_lun(), 0);
    let inquiry = disk.inquiry();
    assert_eq!(
        (inquiry.vendor.as_str(), inquiry.product.as_str()),
        ("ABFS", "usb-sim")
    );
    assert!(inquiry.removable);
}

/// Every byte of the image through `Aligned`, at 512 and at 4096: whole, and odd ranges; every
/// READ within the transfer limit; every command on the allow-list.
#[test]
fn usb_disk_reads_through_aligned() {
    for bs in [BLOCK, BLOCK_4K] {
        let (sim, handle) = new_sim(BLOCKS, bs);
        let src = Aligned::new(open(sim).unwrap()).unwrap();
        let size = BLOCKS * u64::from(bs);
        assert_eq!(src.size(), size);
        assert_eq!(src.logical_block_size(), bs);
        for (offset, len) in [(0, size), (1, 4097), (size - 3, 3), (1000, 300_000)] {
            let mut buf = vec![0; len as usize];
            src.read_at(offset, &mut buf).unwrap();
            assert!(
                buf.iter()
                    .enumerate()
                    .all(|(i, b)| *b == byte(offset + i as u64)),
                "{len} bytes at {offset}, blocks of {bs}"
            );
        }
        let limit = TRANSFER_LIMIT_BYTES / bs;
        let reads: Vec<u16> = handle
            .commands()
            .iter()
            .filter_map(|c| match c {
                Command::Read10 { blocks, .. } => Some(*blocks),
                _ => None,
            })
            .collect();
        assert!(reads.iter().all(|&n| n >= 1 && u32::from(n) <= limit));
        assert!(
            reads.contains(&(limit as u16)),
            "split at the limit {limit}"
        );
        for e in handle.events() {
            assert!(
                matches!(e, Event::Command(_) | Event::GetMaxLun),
                "{e:?} with no fault"
            );
        }
        let allowed = [
            OP_TEST_UNIT_READY,
            OP_REQUEST_SENSE,
            OP_INQUIRY,
            OP_READ_CAPACITY_10,
            OP_SERVICE_ACTION_IN_16,
            OP_READ_10,
            OP_READ_16,
        ];
        assert!(
            handle
                .commands()
                .iter()
                .all(|c| allowed.contains(&c.opcode()))
        );
    }
}

#[test]
fn usb_disk_from_file() {
    let path = std::env::temp_dir().join(format!("abfs-usb-sim-{}.img", std::process::id()));
    std::fs::write(&path, image(64 * u64::from(BLOCK_4K))).unwrap();
    let sim = UsbSim::open(&path, BLOCK_4K);
    std::fs::remove_file(&path).unwrap();
    let disk = open(sim.unwrap()).unwrap();
    assert_eq!((disk.blocks(), disk.block_size()), (64, BLOCK_4K));
    read(&disk, 0, 30).unwrap();
    read(&disk, 63, 1).unwrap();
}

#[test]
fn usb_disk_reads_refused_before_any_io() {
    let (disk, handle) = open_disk(BLOCK, &[]);
    let before = handle.events().len();
    let bs = BLOCK as usize;
    let refused = |lba: u64, len: usize| {
        let mut buf = vec![0; len];
        assert!(
            matches!(
                disk.read_blocks(lba, &mut buf),
                Err(SourceError::OutOfRange { .. })
            ),
            "{len} bytes at LBA {lba}"
        );
    };
    refused(BLOCKS, bs);
    refused(BLOCKS - 1, 2 * bs);
    refused(u64::MAX, bs);
    refused(0, 0);
    refused(0, bs + 1);
    refused(0, 241 * bs);
    assert_eq!(handle.events().len(), before);
}

#[test]
fn usb_disk_capacity_sixteen() {
    let (sim, handle) = new_sim(BLOCKS, BLOCK);
    let ask = [0xFF, 0xFF, 0xFF, 0xFF, 0, 0, 2, 0];
    handle.schedule(When::Op(OP_READ_CAPACITY_10, 0), Fault::Data(ask.to_vec()));
    let disk = open(sim).unwrap();
    assert_eq!(disk.blocks(), BLOCKS);
    assert_eq!(ops(&handle, OP_SERVICE_ACTION_IN_16), 1);
    read(&disk, BLOCKS - 1, 1).unwrap();
}

#[test]
fn usb_disk_init_hostile_answers() {
    let answer = |op: u8, data: Vec<u8>| {
        let (sim, handle) = new_sim(BLOCKS, BLOCK);
        handle.schedule(When::Op(op, 0), Fault::Data(data));
        match open(sim) {
            Err(InitError::Answer { error, .. }) => error,
            other => panic!("{:?}", other.map(|_| ())),
        }
    };
    let mut cdrom = vec![0; 36];
    cdrom[0] = 0x05;
    assert_eq!(
        answer(OP_INQUIRY, cdrom),
        CodecError::NotDirectAccess {
            qualifier: 0,
            device_type: 5
        }
    );
    let mut absent = vec![0; 36];
    absent[0] = 0x20;
    assert!(matches!(
        answer(OP_INQUIRY, absent),
        CodecError::NotDirectAccess { qualifier: 1, .. }
    ));
    assert!(matches!(
        answer(OP_INQUIRY, vec![0; 10]),
        CodecError::Short { got: 10, .. }
    ));
    assert!(matches!(
        answer(OP_READ_CAPACITY_10, vec![0, 0, 0, 9, 0, 0, 2, 8]),
        CodecError::Geometry(_)
    ));
    assert!(matches!(
        answer(OP_READ_CAPACITY_10, vec![0, 0, 0, 9, 0, 0, 0, 0]),
        CodecError::Geometry(_)
    ));
    assert!(matches!(
        answer(OP_READ_CAPACITY_10, vec![0, 0, 0, 9]),
        CodecError::Short { .. }
    ));

    let (sim, handle) = new_sim(BLOCKS, BLOCK);
    handle.schedule(
        When::Op(OP_READ_CAPACITY_10, 0),
        Fault::Data(vec![0xFF, 0xFF, 0xFF, 0xFF, 0, 0, 2, 0]),
    );
    let mut huge = vec![0xFF; 8];
    huge.extend_from_slice(&[0, 0, 0x10, 0]);
    handle.schedule(When::Op(OP_SERVICE_ACTION_IN_16, 0), Fault::Data(huge));
    assert!(matches!(
        open(sim),
        Err(InitError::Answer {
            command: "READ CAPACITY(16)",
            error: CodecError::CapacityOverflow { .. }
        })
    ));
}

/// A block above the transfer limit gives a limit of 0 blocks, which `Aligned` refuses.
#[test]
fn usb_disk_block_above_transfer_limit() {
    let bs = 2 * TRANSFER_LIMIT_BYTES.next_power_of_two();
    let (sim, _) = new_sim(2, bs);
    let disk = open(sim).unwrap();
    assert_eq!(disk.max_blocks_per_read(), 0);
    assert!(matches!(
        Aligned::new(disk),
        Err(SourceError::Geometry { .. })
    ));
}

#[test]
fn usb_disk_max_lun() {
    let cases = [
        (Ok(Some(3)), 3),
        (Ok(Some(15)), 15),
        (Ok(Some(16)), 0),
        (Ok(Some(200)), 0),
        (Ok(None), 0),
        (Err(TransferError::Stall), 0),
        (Err(TransferError::Timeout), 0),
    ];
    for (answer, want) in cases {
        let (sim, handle) = new_sim(BLOCKS, BLOCK);
        handle.set_max_lun(answer);
        assert_eq!(open(sim).unwrap().max_lun(), want, "{answer:?}");
    }
    let (sim, handle) = new_sim(BLOCKS, BLOCK);
    handle.set_max_lun(Err(TransferError::Gone));
    assert_eq!(
        open(sim).err(),
        Some(InitError::Command {
            command: "GET MAX LUN",
            error: SourceError::Gone
        })
    );
}

/// 2.4: stall on data-in: clear halt on bulk-in, read the CSW, then per the CSW.
#[test]
fn usb_disk_stall_on_data() {
    let (disk, handle) = open_disk(BLOCK, &[(read10(0), Fault::StallData)]);
    assert_eq!(read(&disk, 5, 8), Err(sense(MEDIUM_ERROR)));
    assert_eq!(handle.count(&Event::ClearHalt(Pipe::In)), 1);
    assert_eq!(resets(&handle), 0);
    assert_eq!(ops(&handle, OP_REQUEST_SENSE), 1);
    read(&disk, 5, 8).unwrap();

    let (disk, handle) = open_disk(
        BLOCK,
        &[
            (read10(0), Fault::StallData),
            (read10(0), Fault::Sense(POWER_ON)),
        ],
    );
    read(&disk, 5, 8).unwrap();
    assert_eq!(ops(&handle, OP_READ_10), 2);
}

/// 2.4: stall on the CSW: clear halt, read it once more; still failing: reset recovery.
#[test]
fn usb_disk_stall_on_csw() {
    let (disk, handle) = open_disk(BLOCK, &[(read10(0), Fault::StallCsw(1))]);
    read(&disk, 0, 240).unwrap();
    assert_eq!(handle.count(&Event::ClearHalt(Pipe::In)), 1);
    assert_eq!(resets(&handle), 0);
    assert_eq!(ops(&handle, OP_READ_10), 1);

    let (disk, handle) = open_disk(BLOCK, &[(read10(0), Fault::StallCsw(2))]);
    read(&disk, 0, 240).unwrap();
    assert_eq!(resets(&handle), 1);
    assert_eq!(ops(&handle, OP_READ_10), 2);
    assert_eq!(handle.count(&Event::ClearHalt(Pipe::Out)), 1);
}

/// 2.4: an invalid CSW or a phase error: reset recovery, the command once more; twice: an error,
/// not sticky.
#[test]
fn usb_disk_invalid_csw() {
    for fault in [Fault::BadSignature, Fault::BadTag, Fault::PhaseError] {
        let (disk, handle) = open_disk(BLOCK, &[(read10(0), fault.clone())]);
        read(&disk, 7, 3).unwrap();
        assert_eq!(resets(&handle), 1, "{fault:?}");
        assert_eq!(ops(&handle, OP_READ_10), 2);
        assert_eq!(
            handle.events()[handle.events().len() - 4..],
            [
                Event::Reset,
                Event::ClearHalt(Pipe::In),
                Event::ClearHalt(Pipe::Out),
                Event::Command(Command::Read10 { lba: 7, blocks: 3 }),
            ]
        );

        let (disk, handle) = open_disk(BLOCK, &[(read10(0), fault.clone()), (read10(1), fault)]);
        assert_eq!(read(&disk, 7, 3), Err(os(Errno::EPROTO)));
        assert_eq!(resets(&handle), 2);
        read(&disk, 7, 3).unwrap();
    }
}

/// 2.4: fewer bytes than asked is `Io(Short)`, whatever the CSW's residue says; a residue that
/// lies about bytes that all came changes nothing.
#[test]
fn usb_disk_short_data_and_residue_lie() {
    let (disk, _) = open_disk(BLOCK, &[(read10(0), Fault::Short(100))]);
    assert_eq!(
        read(&disk, 0, 1),
        Err(SourceError::Io(IoCause::Short { done: 100 }))
    );
    read(&disk, 0, 1).unwrap();

    let (disk, _) = open_disk(BLOCK, &[(read10(0), Fault::Residue(BLOCK))]);
    read(&disk, 0, 1).unwrap();
}

/// 2.4: a timeout: reset recovery, once more; then `Timeout`, not sticky. On a command with no
/// data stage the CSW times out.
#[test]
fn usb_disk_timeout() {
    let (disk, handle) = open_disk(BLOCK, &[(read10(0), Fault::Timeout)]);
    read(&disk, 1, 1).unwrap();
    assert_eq!(resets(&handle), 1);

    let (disk, handle) = open_disk(
        BLOCK,
        &[(read10(0), Fault::Timeout), (read10(1), Fault::Timeout)],
    );
    assert_eq!(read(&disk, 1, 1), Err(SourceError::Timeout));
    assert_eq!(resets(&handle), 2);
    read(&disk, 1, 1).unwrap();

    let (sim, handle) = new_sim(BLOCKS, BLOCK);
    handle.schedule(When::Op(OP_TEST_UNIT_READY, 0), Fault::Timeout);
    open(sim).unwrap();
    assert_eq!(ops(&handle, OP_TEST_UNIT_READY), 2);
}

/// 2.4: the device gone: `Gone`, sticky, never retried, nothing sent after.
#[test]
fn usb_disk_gone() {
    let (disk, handle) = open_disk(BLOCK, &[(read10(1), Fault::Gone)]);
    read(&disk, 0, 1).unwrap();
    assert_eq!((handle.unfired(), handle.gone()), (1, false));
    assert_eq!(read(&disk, 1, 1), Err(SourceError::Gone));
    assert_eq!((handle.unfired(), handle.gone()), (0, true));
    let after = handle.events().len();
    assert_eq!(read(&disk, 2, 1), Err(SourceError::Gone));
    assert_eq!(handle.events().len(), after);
    assert_eq!(resets(&handle), 0);

    let (sim, handle) = new_sim(BLOCKS, BLOCK);
    handle.schedule(When::Op(OP_INQUIRY, 0), Fault::Gone);
    assert_eq!(
        open(sim).err(),
        Some(InitError::Command {
            command: "INQUIRY",
            error: SourceError::Gone
        })
    );
}

/// 2.4: a failed reset recovery is a sticky `Io`: nothing is sent after it.
#[test]
fn usb_disk_reset_recovery_fails() {
    let (disk, handle) = open_disk(
        BLOCK,
        &[(read10(0), Fault::BadTag), (read10(0), Fault::ResetFails)],
    );
    let failed = os(Errno::EPIPE);
    assert_eq!(read(&disk, 0, 1), Err(failed.clone()));
    let after = handle.events().len();
    assert_eq!(read(&disk, 0, 1), Err(failed));
    assert_eq!(handle.events().len(), after);
    assert_eq!(ops(&handle, OP_READ_10), 1);
}

/// 2.4: UNIT ATTENTION: power on (or another) is sent again; medium may have changed is `Gone`
/// once the disk is open, sticky. At open nothing was read yet: it is sent again too.
#[test]
fn usb_disk_unit_attention() {
    let (sim, handle) = new_sim(BLOCKS, BLOCK);
    handle.schedule(When::Op(OP_TEST_UNIT_READY, 0), Fault::Sense(POWER_ON));
    handle.schedule(
        When::Op(OP_TEST_UNIT_READY, 1),
        Fault::Sense(MEDIUM_CHANGED),
    );
    let disk = open(sim).unwrap();
    assert_eq!(ops(&handle, OP_TEST_UNIT_READY), 3);
    assert_eq!(ops(&handle, OP_REQUEST_SENSE), 2);

    handle.schedule(read10(0), Fault::Sense(POWER_ON));
    read(&disk, 0, 1).unwrap();
    assert_eq!(ops(&handle, OP_READ_10), 2);

    handle.schedule(read10(2), Fault::Sense(MEDIUM_CHANGED));
    assert_eq!(read(&disk, 0, 1), Err(SourceError::Gone));
    let after = handle.events().len();
    assert_eq!(read(&disk, 0, 1), Err(SourceError::Gone));
    assert_eq!(handle.events().len(), after);
}

/// 2.4: NOT READY, becoming ready: sent again up to the named count, then `Io(Sense)`.
#[test]
fn usb_disk_not_ready_then_ready() {
    let (sim, handle) = new_sim(BLOCKS, BLOCK);
    for n in 0..3 {
        handle.schedule(
            When::Op(OP_TEST_UNIT_READY, n),
            Fault::Sense(BECOMING_READY),
        );
    }
    open(sim).unwrap();
    assert_eq!(ops(&handle, OP_TEST_UNIT_READY), 4);

    let (sim, handle) = new_sim(BLOCKS, BLOCK);
    for n in 0..=u64::from(READY_RETRIES) {
        handle.schedule(
            When::Op(OP_TEST_UNIT_READY, n),
            Fault::Sense(BECOMING_READY),
        );
    }
    assert_eq!(
        open(sim).err(),
        Some(InitError::Command {
            command: "TEST UNIT READY",
            error: sense(BECOMING_READY)
        })
    );
    assert_eq!(ops(&handle, OP_TEST_UNIT_READY), READY_RETRIES as usize + 1);

    let retries = u64::from(SENSE_RETRIES);
    let faults: Vec<_> = (0..retries)
        .map(|n| (read10(n), Fault::Sense(BECOMING_READY)))
        .collect();
    let (disk, handle) = open_disk(BLOCK, &faults);
    read(&disk, 0, 1).unwrap();
    assert_eq!(ops(&handle, OP_READ_10), SENSE_RETRIES as usize + 1);

    let faults: Vec<_> = (0..=retries)
        .map(|n| (read10(n), Fault::Sense(POWER_ON)))
        .collect();
    let (disk, _) = open_disk(BLOCK, &faults);
    assert_eq!(read(&disk, 0, 1), Err(sense(POWER_ON)));
    read(&disk, 0, 1).unwrap();
}

/// 2.4: MEDIUM ERROR and other keys: `Io(Sense)` at once, not sent again; a REQUEST SENSE that
/// fails too is `Io(EIO)`.
#[test]
fn usb_disk_medium_error() {
    let (disk, handle) = open_disk(BLOCK, &[(read10(0), Fault::Sense(MEDIUM_ERROR))]);
    assert_eq!(read(&disk, 0, 1), Err(sense(MEDIUM_ERROR)));
    assert_eq!(ops(&handle, OP_READ_10), 1);
    read(&disk, 0, 1).unwrap();

    let (disk, _) = open_disk(
        BLOCK,
        &[
            (read10(0), Fault::Sense(MEDIUM_ERROR)),
            (When::Op(OP_REQUEST_SENSE, 0), Fault::Sense(POWER_ON)),
        ],
    );
    assert_eq!(read(&disk, 0, 1), Err(os(Errno::EIO)));

    let (disk, _) = open_disk(
        BLOCK,
        &[
            (read10(0), Fault::Sense(MEDIUM_ERROR)),
            (When::Op(OP_REQUEST_SENSE, 0), Fault::Data(vec![0x70, 0, 3])),
        ],
    );
    assert_eq!(read(&disk, 0, 1), Err(os(Errno::EIO)));
}

/// The sim itself: a CBW off the allow-list (WRITE(10)) is refused and both pipes stay halted
/// until a reset, as BOT 6.6.1 asks; so is a CBW sent while a CSW is due.
#[test]
fn usb_sim_refuses_what_is_not_allow_listed() {
    let (mut sim, handle) = new_sim(BLOCKS, BLOCK);
    let t = Duration::ZERO;
    let mut cbw = [0; CBW_LEN];
    cbw[0..4].copy_from_slice(&CBW_SIGNATURE.to_le_bytes());
    cbw[14] = 10;
    cbw[15] = 0x2A;
    assert_eq!(sim.bulk_out(&cbw, t), Ok(CBW_LEN));
    assert_eq!(
        handle.events(),
        [Event::Refused(CodecError::NotAllowed(0x2A))]
    );
    let mut csw = [0; CSW_LEN];
    assert_eq!(sim.bulk_in(&mut csw, t), Err(TransferError::Stall));
    sim.clear_halt(Pipe::In).unwrap();
    assert_eq!(sim.bulk_in(&mut csw, t), Err(TransferError::Stall));
    sim.reset(t).unwrap();
    sim.clear_halt(Pipe::In).unwrap();
    sim.clear_halt(Pipe::Out).unwrap();
    assert_eq!(sim.bulk_in(&mut csw, t), Err(TransferError::Timeout));

    let tur = Cbw::new(1, 0, Command::TestUnitReady, BLOCK)
        .unwrap()
        .encode();
    assert_eq!(sim.bulk_out(&tur, t), Ok(CBW_LEN));
    assert_eq!(sim.bulk_out(&tur, t), Ok(CBW_LEN));
    assert_eq!(handle.events().last(), Some(&Event::OutOfStep));
    assert!(UsbSim::new(vec![0; 100], BLOCK).is_err());
    assert!(UsbSim::new(Vec::new(), BLOCK).is_err());
}
