// SPDX-License-Identifier: GPL-2.0-only

use super::bot::{CBW_LEN, CBW_SIGNATURE, CSW_LEN, CSW_SIGNATURE, Cbw, Csw, CswStatus, MAX_LUN};
use super::scsi::*;
use super::*;

use bcachefs_kernel::os::block_source::IoCause;

const BLOCK: u32 = 512;
const BLOCK_4K: u32 = 4096;

/// One of each command, the reads at the edges of READ(10)'s range. The match has no wildcard: a
/// new variant fails to compile here until the allow-list test sees it.
fn every_command() -> Vec<Command> {
    let all = vec![
        Command::TestUnitReady,
        Command::RequestSense,
        Command::Inquiry,
        Command::ReadCapacity10,
        Command::ReadCapacity16,
        Command::Read10 {
            lba: u32::MAX,
            blocks: u16::MAX,
        },
        Command::Read16 {
            lba: u64::MAX,
            blocks: u32::MAX,
        },
    ];
    for c in &all {
        match c {
            Command::TestUnitReady
            | Command::RequestSense
            | Command::Inquiry
            | Command::ReadCapacity10
            | Command::ReadCapacity16
            | Command::Read10 { .. }
            | Command::Read16 { .. } => {}
        }
    }
    all
}

/// plan-goal5 section 2.2: the opcodes a command may have.
const ALLOWED: [u8; 7] = [0x00, 0x03, 0x12, 0x25, 0x28, 0x88, 0x9E];

/// plan-goal5 section 2.2: opcodes never built, each with its name. Every WRITE and VERIFY form,
/// what formats, unmaps, flushes, selects modes, spins, locks, passes through, diagnoses, sends
/// security data, writes buffers; and the other medium-changing commands of SBC and SPC.
const FORBIDDEN: [(u8, &str); 33] = [
    (0x04, "FORMAT UNIT"),
    (0x07, "REASSIGN BLOCKS"),
    (0x0A, "WRITE(6)"),
    (0x15, "MODE SELECT(6)"),
    (0x1B, "START STOP UNIT"),
    (0x1D, "SEND DIAGNOSTIC"),
    (0x1E, "PREVENT ALLOW MEDIUM REMOVAL"),
    (0x2A, "WRITE(10)"),
    (0x2E, "WRITE AND VERIFY(10)"),
    (0x2F, "VERIFY(10)"),
    (0x35, "SYNCHRONIZE CACHE(10)"),
    (0x3B, "WRITE BUFFER"),
    (0x3F, "WRITE LONG(10)"),
    (0x41, "WRITE SAME(10)"),
    (0x42, "UNMAP"),
    (0x4C, "LOG SELECT"),
    (0x55, "MODE SELECT(10)"),
    (0x5F, "PERSISTENT RESERVE OUT"),
    (0x7F, "variable length (WRITE(32), VERIFY(32))"),
    (0x85, "ATA PASS-THROUGH(16)"),
    (0x89, "COMPARE AND WRITE"),
    (0x8A, "WRITE(16)"),
    (0x8E, "WRITE AND VERIFY(16)"),
    (0x8F, "VERIFY(16)"),
    (0x91, "SYNCHRONIZE CACHE(16)"),
    (0x93, "WRITE SAME(16)"),
    (0x9C, "WRITE ATOMIC(16)"),
    (0x9F, "SERVICE ACTION OUT(16)"),
    (0xA1, "ATA PASS-THROUGH(12)"),
    (0xAA, "WRITE(12)"),
    (0xAE, "WRITE AND VERIFY(12)"),
    (0xAF, "VERIFY(12)"),
    (0xB5, "SECURITY PROTOCOL OUT"),
];

#[test]
fn usb_allow_list_only_read_opcodes() {
    for cmd in every_command() {
        let op = cmd.opcode();
        assert!(ALLOWED.contains(&op), "{} has opcode {op:#04x}", cmd.name());
        assert_eq!(cmd.cdb().as_bytes()[0], op, "{}", cmd.name());
        for (bad, name) in FORBIDDEN {
            assert_ne!(op, bad, "{} has the opcode of {name}", cmd.name());
        }
    }
    for (bad, name) in FORBIDDEN {
        assert!(!ALLOWED.contains(&bad), "{name} is in the allowed list");
        let mut cdb = [0u8; 16];
        cdb[0] = bad;
        for len in [6, 10, 12, 16] {
            assert_eq!(
                Command::decode(&cdb[..len]),
                Err(CodecError::NotAllowed(bad)),
                "{name}"
            );
        }
    }
}

#[test]
fn usb_allow_list_every_opcode_outside_refused() {
    for op in 0..=u8::MAX {
        if ALLOWED.contains(&op) {
            continue;
        }
        let mut cdb = [0u8; 16];
        cdb[0] = op;
        assert_eq!(Command::decode(&cdb), Err(CodecError::NotAllowed(op)));
    }
}

#[test]
fn usb_allow_list_service_action_in_only_read_capacity() {
    let mut cdb = Command::ReadCapacity16.cdb().as_bytes().to_vec();
    for sa in 0..=u8::MAX {
        cdb[1] = sa;
        let got = Command::decode(&cdb);
        if sa == SA_READ_CAPACITY_16 {
            assert_eq!(got, Ok(Command::ReadCapacity16));
        } else {
            assert_eq!(got, Err(CodecError::NotAllowed(OP_SERVICE_ACTION_IN_16)));
        }
    }
}

#[test]
fn usb_allow_list_every_command_data_in_or_none() {
    for cmd in every_command() {
        let cbw = Cbw::new(1, 0, cmd, 1).expect("a CBW for every command at block size 1");
        let flags = cbw.encode()[12];
        if cbw.data_len() == 0 {
            assert_eq!(flags, 0, "{}", cmd.name());
        } else {
            assert_eq!(flags, 0x80, "{}", cmd.name());
        }
    }
}

#[test]
fn usb_cdb_test_unit_ready() {
    assert_eq!(
        Command::TestUnitReady.cdb().as_bytes(),
        [0x00, 0, 0, 0, 0, 0]
    );
    assert_eq!(Command::TestUnitReady.transfer_len(BLOCK), Ok(0));
}

#[test]
fn usb_cdb_request_sense() {
    // opcode, DESC = 0 (fixed format), reserved, reserved, allocation length 18, control
    assert_eq!(
        Command::RequestSense.cdb().as_bytes(),
        [0x03, 0, 0, 0, 18, 0]
    );
    assert_eq!(Command::RequestSense.transfer_len(BLOCK), Ok(18));
}

#[test]
fn usb_cdb_inquiry() {
    // opcode, EVPD = 0, page code 0, allocation length 36 (big-endian, bytes 3-4), control
    assert_eq!(Command::Inquiry.cdb().as_bytes(), [0x12, 0, 0, 0, 36, 0]);
    assert_eq!(Command::Inquiry.transfer_len(BLOCK), Ok(36));
}

#[test]
fn usb_cdb_read_capacity_10() {
    // opcode, reserved, LBA 0 (bytes 2-5), reserved, reserved, PMI = 0, control
    assert_eq!(
        Command::ReadCapacity10.cdb().as_bytes(),
        [0x25, 0, 0, 0, 0, 0, 0, 0, 0, 0]
    );
    assert_eq!(Command::ReadCapacity10.transfer_len(BLOCK), Ok(8));
}

#[test]
fn usb_cdb_read_capacity_16() {
    // opcode 0x9E, service action 0x10, LBA 0 (bytes 2-9), allocation length 32 (bytes 10-13),
    // PMI = 0, control
    assert_eq!(
        Command::ReadCapacity16.cdb().as_bytes(),
        [0x9E, 0x10, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 32, 0, 0]
    );
    assert_eq!(Command::ReadCapacity16.transfer_len(BLOCK), Ok(32));
}

#[test]
fn usb_cdb_read_10() {
    // opcode, flags 0, LBA (bytes 2-5), group 0, transfer length (bytes 7-8), control
    let cmd = Command::Read10 {
        lba: 0x0102_0304,
        blocks: 0x0506,
    };
    assert_eq!(cmd.cdb().as_bytes(), [0x28, 0, 1, 2, 3, 4, 0, 5, 6, 0]);
    assert_eq!(cmd.transfer_len(BLOCK), Ok(0x0506 * 512));
}

#[test]
fn usb_cdb_read_16() {
    // opcode, flags 0, LBA (bytes 2-9), transfer length (bytes 10-13), group 0, control
    let cmd = Command::Read16 {
        lba: 0x0102_0304_0506_0708,
        blocks: 0x090A_0B0C,
    };
    assert_eq!(
        cmd.cdb().as_bytes(),
        [0x88, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 0xA, 0xB, 0xC, 0, 0]
    );
    assert_eq!(
        cmd.transfer_len(BLOCK),
        Err(CodecError::TransferTooLarge {
            blocks: 0x090A_0B0C,
            block_size: 512
        })
    );
}

#[test]
fn usb_read_picks_10_or_16() {
    assert_eq!(
        Command::read(0, 1),
        Ok(Command::Read10 { lba: 0, blocks: 1 })
    );
    assert_eq!(
        Command::read(u64::from(u32::MAX), 1),
        Ok(Command::Read10 {
            lba: u32::MAX,
            blocks: 1
        })
    );
    assert_eq!(
        Command::read(u64::from(u32::MAX), 2),
        Ok(Command::Read16 {
            lba: u64::from(u32::MAX),
            blocks: 2
        })
    );
    assert_eq!(
        Command::read(1 << 32, 1),
        Ok(Command::Read16 {
            lba: 1 << 32,
            blocks: 1
        })
    );
    assert_eq!(
        Command::read(0, 0x1_0000),
        Ok(Command::Read16 {
            lba: 0,
            blocks: 0x1_0000
        })
    );
    assert_eq!(Command::read(7, 0), Err(CodecError::EmptyRead));
    assert_eq!(
        Command::read(u64::MAX, 1),
        Ok(Command::Read16 {
            lba: u64::MAX,
            blocks: 1
        })
    );
    assert_eq!(
        Command::read(u64::MAX, 2),
        Err(CodecError::ReadRange {
            lba: u64::MAX,
            blocks: 2
        })
    );
}

#[test]
fn usb_transfer_len_overflow() {
    let cmd = Command::Read16 {
        lba: 0,
        blocks: 1 << 20,
    };
    assert_eq!(
        cmd.transfer_len(BLOCK_4K),
        Err(CodecError::TransferTooLarge {
            blocks: 1 << 20,
            block_size: BLOCK_4K
        })
    );
    let cmd = Command::Read16 {
        lba: 0,
        blocks: (1 << 20) - 1,
    };
    assert_eq!(cmd.transfer_len(BLOCK_4K), Ok(u32::MAX - 4095));
}

#[test]
fn usb_cdb_decode_round_trip() {
    for cmd in every_command() {
        assert_eq!(
            Command::decode(cmd.cdb().as_bytes()),
            Ok(cmd),
            "{}",
            cmd.name()
        );
    }
}

#[test]
fn usb_cdb_decode_refuses_other_layouts() {
    assert_eq!(
        Command::decode(&[]),
        Err(CodecError::Short {
            what: "command block",
            needed: 1,
            got: 0
        })
    );
    for cmd in every_command() {
        let cdb = cmd.cdb();
        let cdb = cdb.as_bytes();
        let op = cdb[0];
        for len in 1..=16 {
            let mut other = [0u8; 16];
            other[..len.min(cdb.len())].copy_from_slice(&cdb[..len.min(cdb.len())]);
            if len != cdb.len() {
                assert!(
                    matches!(
                        Command::decode(&other[..len]),
                        Err(CodecError::Length { .. })
                    ),
                    "{} at {len} bytes",
                    cmd.name()
                );
            }
        }
        // a flag our encoder never sets (byte 1: DPO, FUA, RDPROTECT, EVPD, PMI's neighbours)
        // or a control byte: refused; byte 1 of SERVICE ACTION IN is the service action
        let mut flagged = cdb.to_vec();
        if op == OP_SERVICE_ACTION_IN_16 {
            flagged[14] = 0x01;
        } else {
            flagged[1] |= 0x08;
        }
        assert_eq!(
            Command::decode(&flagged),
            Err(CodecError::CdbLayout { opcode: op }),
            "{}",
            cmd.name()
        );
        let mut control = cdb.to_vec();
        *control.last_mut().expect("a CDB has bytes") = 0x04;
        assert_eq!(
            Command::decode(&control),
            Err(CodecError::CdbLayout { opcode: op }),
            "{}",
            cmd.name()
        );
    }
}

/// A CBW written out field by field, as BOT section 5.1 lays it out.
fn cbw_bytes(tag: u32, data_len: u32, flags: u8, lun: u8, cdb: &[u8]) -> [u8; CBW_LEN] {
    let mut b = [0u8; CBW_LEN];
    b[0..4].copy_from_slice(b"USBC");
    b[4..8].copy_from_slice(&tag.to_le_bytes());
    b[8..12].copy_from_slice(&data_len.to_le_bytes());
    b[12] = flags;
    b[13] = lun;
    b[14] = cdb.len() as u8;
    b[15..15 + cdb.len()].copy_from_slice(cdb);
    b
}

#[test]
fn usb_cbw_encode_layout() {
    assert_eq!(CBW_SIGNATURE.to_le_bytes(), *b"USBC");
    let read = Command::read(0x0102_0304, 8).expect("a read");
    let cbw = Cbw::new(0xDEAD_BEEF, 3, read, BLOCK).expect("a CBW");
    assert_eq!(
        cbw.encode(),
        cbw_bytes(
            0xDEAD_BEEF,
            4096,
            0x80,
            3,
            &[0x28, 0, 1, 2, 3, 4, 0, 0, 8, 0]
        )
    );
    let tur = Cbw::new(7, 0, Command::TestUnitReady, BLOCK).expect("a CBW");
    assert_eq!(tur.encode(), cbw_bytes(7, 0, 0x00, 0, &[0; 6]));
    let cap = Cbw::new(8, MAX_LUN, Command::ReadCapacity16, BLOCK_4K).expect("a CBW");
    assert_eq!(
        cap.encode(),
        cbw_bytes(
            8,
            32,
            0x80,
            15,
            &[0x9E, 0x10, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 32, 0, 0]
        )
    );
}

#[test]
fn usb_cbw_new_checks() {
    assert_eq!(
        Cbw::new(1, MAX_LUN + 1, Command::Inquiry, BLOCK),
        Err(CodecError::Lun(16))
    );
    let huge = Command::Read16 {
        lba: 0,
        blocks: u32::MAX,
    };
    assert_eq!(
        Cbw::new(1, 0, huge, BLOCK),
        Err(CodecError::TransferTooLarge {
            blocks: u32::MAX,
            block_size: BLOCK
        })
    );
}

#[test]
fn usb_cbw_decode_round_trip() {
    for (tag, cmd) in every_command().into_iter().enumerate() {
        let cbw = Cbw::new(tag as u32, 2, cmd, 1).expect("a CBW at block size 1");
        assert_eq!(Cbw::decode(&cbw.encode()), Ok(cbw), "{}", cmd.name());
    }
}

#[test]
fn usb_cbw_decode_checks() {
    let good = Cbw::new(5, 0, Command::Inquiry, BLOCK)
        .expect("a CBW")
        .encode();
    for len in 0..=40 {
        let mut b = vec![0u8; len];
        let n = len.min(CBW_LEN);
        b[..n].copy_from_slice(&good[..n]);
        let got = Cbw::decode(&b);
        if len == CBW_LEN {
            assert!(got.is_ok());
        } else {
            assert_eq!(
                got,
                Err(CodecError::Length {
                    what: "CBW",
                    expected: 31,
                    got: len
                })
            );
        }
    }
    let mut bad = good;
    bad[0] = b'X';
    assert!(matches!(
        Cbw::decode(&bad),
        Err(CodecError::Signature { what: "CBW", .. })
    ));
    for flags in [0x00, 0x01, 0x81, 0x40] {
        let mut bad = good;
        bad[12] = flags;
        assert_eq!(Cbw::decode(&bad), Err(CodecError::Flags(flags)));
    }
    let mut out_no_data = cbw_bytes(1, 0, 0x80, 0, &[0; 6]);
    assert_eq!(Cbw::decode(&out_no_data), Err(CodecError::Flags(0x80)));
    out_no_data[12] = 0;
    assert_eq!(
        Cbw::decode(&out_no_data),
        Ok(Cbw::new(1, 0, Command::TestUnitReady, BLOCK).expect("a CBW"))
    );
    let mut bad = good;
    bad[13] = 16;
    assert_eq!(Cbw::decode(&bad), Err(CodecError::Lun(16)));
    for cb_len in [0, 17, 255] {
        let mut bad = good;
        bad[14] = cb_len;
        assert_eq!(Cbw::decode(&bad), Err(CodecError::CdbLength(cb_len)));
    }
    let write10 = cbw_bytes(1, 512, 0x80, 0, &[0x2A, 0, 0, 0, 0, 0, 0, 0, 1, 0]);
    assert_eq!(Cbw::decode(&write10), Err(CodecError::NotAllowed(0x2A)));
}

/// A CSW written out field by field, as BOT section 5.2 lays it out.
fn csw_bytes(tag: u32, residue: u32, status: u8) -> [u8; CSW_LEN] {
    let mut b = [0u8; CSW_LEN];
    b[0..4].copy_from_slice(b"USBS");
    b[4..8].copy_from_slice(&tag.to_le_bytes());
    b[8..12].copy_from_slice(&residue.to_le_bytes());
    b[12] = status;
    b
}

fn sent_read() -> Cbw {
    Cbw::new(0x1234_5678, 0, Command::read(0, 8).expect("a read"), BLOCK).expect("a CBW")
}

#[test]
fn usb_csw_encode_layout() {
    assert_eq!(CSW_SIGNATURE.to_le_bytes(), *b"USBS");
    for (status, byte) in [
        (CswStatus::Passed, 0),
        (CswStatus::Failed, 1),
        (CswStatus::PhaseError, 2),
    ] {
        let csw = Csw {
            tag: 0x0A0B_0C0D,
            residue: 17,
            status,
        };
        assert_eq!(csw.encode(), csw_bytes(0x0A0B_0C0D, 17, byte));
    }
}

#[test]
fn usb_csw_decode_every_length() {
    let sent = sent_read();
    let good = csw_bytes(sent.tag(), 0, 0);
    for len in 0..=CSW_LEN + 18 {
        let mut b = vec![0u8; len];
        let n = len.min(CSW_LEN);
        b[..n].copy_from_slice(&good[..n]);
        let got = Csw::decode(&b, &sent);
        if len == CSW_LEN {
            assert_eq!(
                got,
                Ok(Csw {
                    tag: sent.tag(),
                    residue: 0,
                    status: CswStatus::Passed
                })
            );
        } else {
            assert_eq!(
                got,
                Err(CodecError::Length {
                    what: "CSW",
                    expected: 13,
                    got: len
                }),
                "length {len}"
            );
        }
    }
}

#[test]
fn usb_csw_decode_bad_fields() {
    let sent = sent_read();
    let tag = sent.tag();
    let mut bad = csw_bytes(tag, 0, 0);
    bad[3] = b'C';
    assert_eq!(
        Csw::decode(&bad, &sent),
        Err(CodecError::Signature {
            what: "CSW",
            found: 0x4342_5355
        })
    );
    assert_eq!(
        Csw::decode(&csw_bytes(tag + 1, 0, 0), &sent),
        Err(CodecError::Tag {
            sent: tag,
            found: tag + 1
        })
    );
    for status in 3..=u8::MAX {
        assert_eq!(
            Csw::decode(&csw_bytes(tag, 0, status), &sent),
            Err(CodecError::Status(status))
        );
    }
    let asked = sent.data_len();
    for status in [0, 1] {
        assert!(Csw::decode(&csw_bytes(tag, asked, status), &sent).is_ok());
        assert_eq!(
            Csw::decode(&csw_bytes(tag, asked + 1, status), &sent),
            Err(CodecError::Residue {
                residue: asked + 1,
                asked
            })
        );
        assert_eq!(
            Csw::decode(&csw_bytes(tag, u32::MAX, status), &sent),
            Err(CodecError::Residue {
                residue: u32::MAX,
                asked
            })
        );
    }
    assert_eq!(
        Csw::decode(&csw_bytes(tag, u32::MAX, 2), &sent),
        Ok(Csw {
            tag,
            residue: u32::MAX,
            status: CswStatus::PhaseError
        })
    );
    assert_eq!(
        Csw::decode(&csw_bytes(tag, 3, 1), &sent),
        Ok(Csw {
            tag,
            residue: 3,
            status: CswStatus::Failed
        })
    );
}

#[test]
fn usb_csw_no_data_residue() {
    let sent = Cbw::new(9, 0, Command::TestUnitReady, BLOCK).expect("a CBW");
    assert!(Csw::decode(&csw_bytes(9, 0, 0), &sent).is_ok());
    assert_eq!(
        Csw::decode(&csw_bytes(9, 1, 0), &sent),
        Err(CodecError::Residue {
            residue: 1,
            asked: 0
        })
    );
}

/// Standard INQUIRY data: device byte, removable byte, version, format, additional length 31,
/// three flag bytes, then vendor (8), product (16) and revision (4).
fn inquiry_bytes(device: u8, vendor: &[u8; 8], product: &[u8; 16], rev: &[u8; 4]) -> Vec<u8> {
    let mut b = vec![device, 0x80, 0x06, 0x02, 31, 0, 0, 0];
    b.extend_from_slice(vendor);
    b.extend_from_slice(product);
    b.extend_from_slice(rev);
    b
}

#[test]
fn usb_inquiry_parse() {
    let b = inquiry_bytes(0x00, b"Generic ", b"Flash Disk      ", b"8.07");
    let inq = Inquiry::parse(&b).expect("standard INQUIRY data");
    assert_eq!(
        inq,
        Inquiry {
            qualifier: 0,
            device_type: 0,
            removable: true,
            vendor: "Generic".into(),
            product: "Flash Disk".into(),
            revision: "8.07".into(),
        }
    );
    assert_eq!(inq.check_direct_access(), Ok(()));
    let mut longer = b.clone();
    longer.extend_from_slice(&[0xFF; 60]);
    assert_eq!(Inquiry::parse(&longer), Ok(inq));
}

#[test]
fn usb_inquiry_short_and_hostile() {
    let b = inquiry_bytes(0x00, b"Generic ", b"Flash Disk      ", b"8.07");
    for len in 0..36 {
        assert_eq!(
            Inquiry::parse(&b[..len]),
            Err(CodecError::Short {
                what: "INQUIRY data",
                needed: 36,
                got: len
            })
        );
    }
    let hostile = inquiry_bytes(0xFF, b"\0\x1b[2J\xff  ", &[0xC3; 16], b"\n\r\t ");
    let inq = Inquiry::parse(&hostile).expect("parsed, strings made printable");
    assert_eq!(inq.vendor, "??[2J?");
    assert_eq!(inq.product, "?".repeat(16));
    assert_eq!(inq.revision, "???");
    assert_eq!(
        inq.check_direct_access(),
        Err(CodecError::NotDirectAccess {
            qualifier: 7,
            device_type: 0x1F
        })
    );
    // a CD-ROM (type 5), and a disk not connected (qualifier 1)
    for (device, qualifier, device_type) in [(0x05, 0, 5), (0x20, 1, 0)] {
        let b = inquiry_bytes(device, b"Generic ", b"Flash Disk      ", b"8.07");
        assert_eq!(
            Inquiry::parse(&b).expect("parsed").check_direct_access(),
            Err(CodecError::NotDirectAccess {
                qualifier,
                device_type
            })
        );
    }
}

fn cap10(last_lba: u32, block: u32) -> Vec<u8> {
    [last_lba.to_be_bytes(), block.to_be_bytes()].concat()
}

fn cap16(last_lba: u64, block: u32) -> Vec<u8> {
    let mut b = vec![0u8; 32];
    b[0..8].copy_from_slice(&last_lba.to_be_bytes());
    b[8..12].copy_from_slice(&block.to_be_bytes());
    b
}

#[test]
fn usb_capacity_10_parse() {
    // the owner's stick (decision E12): 122,880,000 blocks of 512 bytes
    let got = parse_capacity_10(&cap10(122_880_000 - 1, BLOCK)).expect("a capacity");
    let Capacity10::Known(cap) = got else {
        panic!("{got:?}: not a known capacity");
    };
    assert_eq!(cap.blocks(), 122_880_000);
    assert_eq!(cap.block_size(), 512);
    assert_eq!(cap.bytes(), 62_914_560_000);
    let Ok(Capacity10::Known(cap)) = parse_capacity_10(&cap10(0, BLOCK_4K)) else {
        panic!("one block of 4096: a capacity");
    };
    assert_eq!((cap.blocks(), cap.bytes()), (1, 4096));
    let mut longer = cap10(7, BLOCK);
    longer.push(0xFF);
    assert!(matches!(
        parse_capacity_10(&longer),
        Ok(Capacity10::Known(_))
    ));
    assert_eq!(
        parse_capacity_10(&cap10(u32::MAX, BLOCK)),
        Ok(Capacity10::AskSixteen)
    );
    assert_eq!(
        parse_capacity_10(&cap10(u32::MAX, 0)),
        Ok(Capacity10::AskSixteen)
    );
    let Ok(Capacity10::Known(cap)) = parse_capacity_10(&cap10(u32::MAX - 1, BLOCK_4K)) else {
        panic!("the largest READ CAPACITY(10) answer: a capacity");
    };
    assert_eq!(cap.bytes(), ((1u64 << 32) - 1) << 12);
}

#[test]
fn usb_capacity_10_short_and_hostile() {
    let b = cap10(100, BLOCK);
    for len in 0..8 {
        assert_eq!(
            parse_capacity_10(&b[..len]),
            Err(CodecError::Short {
                what: "READ CAPACITY(10) data",
                needed: 8,
                got: len
            })
        );
    }
    for block in [0, 1, 256, 511, 520, 1000, 4097, 0x8000_0001, u32::MAX] {
        assert!(
            matches!(
                parse_capacity_10(&cap10(100, block)),
                Err(CodecError::Geometry(_))
            ),
            "block length {block}"
        );
    }
}

#[test]
fn usb_capacity_16_parse() {
    let cap = parse_capacity_16(&cap16((1 << 40) - 1, BLOCK_4K)).expect("a capacity");
    assert_eq!((cap.blocks(), cap.block_size()), (1 << 40, 4096));
    assert_eq!(cap.bytes(), 1 << 52);
    let b = cap16(u64::from(u32::MAX), BLOCK);
    for len in 12..=32 {
        assert!(parse_capacity_16(&b[..len]).is_ok(), "{len} bytes");
    }
    for len in 0..12 {
        assert_eq!(
            parse_capacity_16(&b[..len]),
            Err(CodecError::Short {
                what: "READ CAPACITY(16) data",
                needed: 12,
                got: len
            })
        );
    }
}

#[test]
fn usb_capacity_16_hostile() {
    for (last, block) in [
        (u64::MAX, BLOCK),
        (u64::MAX / 512, BLOCK),
        (u64::MAX >> 12, BLOCK_4K),
        (1 << 63, 1 << 31),
    ] {
        assert_eq!(
            parse_capacity_16(&cap16(last, block)),
            Err(CodecError::CapacityOverflow {
                last_lba: last,
                block_size: block
            }),
            "last LBA {last}, block {block}"
        );
    }
    let largest = (u64::MAX >> 12) - 1;
    assert_eq!(
        parse_capacity_16(&cap16(largest, BLOCK_4K)).map(|c| c.bytes()),
        Ok((largest + 1) << 12)
    );
    for block in [0, 7, 513, 3 << 10, u32::MAX] {
        assert!(matches!(
            parse_capacity_16(&cap16(1000, block)),
            Err(CodecError::Geometry(_))
        ));
    }
}

fn fixed_sense(code: u8, key: u8, asc: u8, ascq: u8) -> Vec<u8> {
    let mut b = vec![0u8; 18];
    b[0] = code;
    b[2] = key;
    b[7] = 10;
    b[12] = asc;
    b[13] = ascq;
    b
}

#[test]
fn usb_sense_fixed() {
    let b = fixed_sense(0x70, KEY_UNIT_ATTENTION, ASC_MEDIUM_MAY_HAVE_CHANGED, 0);
    assert_eq!(
        Sense::parse(&b),
        Ok(Sense {
            key: 6,
            asc: 0x28,
            ascq: 0,
            deferred: false
        })
    );
    // VALID bit set, FILEMARK/EOM/ILI bits around the key: masked off
    let b = fixed_sense(
        0xF1,
        0xE0 | KEY_NOT_READY,
        ASC_NOT_READY,
        ASCQ_BECOMING_READY,
    );
    assert_eq!(
        Sense::parse(&b),
        Ok(Sense {
            key: 2,
            asc: 4,
            ascq: 1,
            deferred: true
        })
    );
    for len in 14..=18 {
        assert!(Sense::parse(&b[..len]).is_ok());
    }
    for len in 1..14 {
        assert_eq!(
            Sense::parse(&b[..len]),
            Err(CodecError::Short {
                what: "fixed-format sense data",
                needed: 14,
                got: len
            })
        );
    }
    assert_eq!(
        IoCause::from(Sense::parse(&fixed_sense(0x70, 3, 0x11, 0)).expect("sense")),
        IoCause::Sense {
            key: 3,
            asc: 0x11,
            ascq: 0
        }
    );
}

#[test]
fn usb_sense_descriptor_and_hostile() {
    let b = [0x72, 0x03, 0x11, 0x04, 0, 0, 0, 0];
    assert_eq!(
        Sense::parse(&b),
        Ok(Sense {
            key: 3,
            asc: 0x11,
            ascq: 4,
            deferred: false
        })
    );
    let deferred = Sense::parse(&[0x73, 0x06, 0x29, 0x00]).expect("sense");
    assert!(deferred.deferred);
    let said = deferred.to_string();
    assert!(
        said.starts_with(&IoCause::from(deferred).to_string()),
        "{said}"
    );
    assert!(
        said.ends_with("(deferred: about an earlier command)"),
        "{said}"
    );
    let current = Sense {
        deferred: false,
        ..deferred
    };
    assert_eq!(current.to_string(), IoCause::from(current).to_string());
    assert_eq!(
        Sense::parse(&b[..3]),
        Err(CodecError::Short {
            what: "descriptor-format sense data",
            needed: 4,
            got: 3
        })
    );
    assert_eq!(
        Sense::parse(&[]),
        Err(CodecError::Short {
            what: "sense data",
            needed: 1,
            got: 0
        })
    );
    for code in (0..=0x7F).filter(|c| !(0x70..=0x73).contains(c)) {
        assert_eq!(
            Sense::parse(&fixed_sense(code, 0, 0, 0)),
            Err(CodecError::SenseFormat(code))
        );
    }
}

#[test]
fn usb_errors_say_what_failed() {
    let msgs = [
        CodecError::Tag { sent: 1, found: 2 }.to_string(),
        CodecError::NotAllowed(0x2A).to_string(),
        CodecError::Residue {
            residue: 9,
            asked: 8,
        }
        .to_string(),
    ];
    assert_eq!(
        msgs,
        [
            "CSW: tag 0x00000002 answers no CBW sent (sent 0x00000001)",
            "SCSI opcode 0x2a is not on the read-only allow-list",
            "CSW: residue 9 above the 8 bytes asked",
        ]
    );
}

#[test]
fn usb_transfer_errors_as_errnos() {
    let n = |e: Errno| i32::from(e.get());
    let kinds = [
        (TransferError::Stall, n(Errno::EPIPE)),
        (TransferError::Timeout, n(Errno::ETIMEDOUT)),
        (TransferError::Gone, n(Errno::ENODEV)),
        (TransferError::Refused, n(Errno::EACCES)),
        (TransferError::Os(n(Errno::EPROTO)), n(Errno::EPROTO)),
    ];
    for (kind, errno) in kinds {
        assert_eq!(kind.errno(), errno, "{kind:?}");
        assert_eq!(
            kind.os_error(),
            SourceError::Io(IoCause::Os(errno)),
            "{kind:?}"
        );
    }
    assert_eq!(
        os_error(Errno::EINVAL),
        SourceError::Io(IoCause::Os(n(Errno::EINVAL)))
    );
}
