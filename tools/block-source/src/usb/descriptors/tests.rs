// SPDX-License-Identifier: GPL-2.0-only

use super::*;

const IN: u8 = 0x81;
const OUT: u8 = 0x02;
const BULK: u8 = 0x02;
const INTERRUPT: u8 = 0x03;
const PACKET: u16 = 512;
/// A class-specific descriptor type (CS_INTERFACE), skipped by the walk.
const CS_INTERFACE: u8 = 0x24;
/// The SuperSpeed endpoint companion descriptor type.
const SS_COMPANION: u8 = 0x30;
const HID: u8 = 0x03;
const UAS: u8 = 0x62;

fn device(configurations: u8) -> Vec<u8> {
    let mut d = vec![0; 18];
    d[0] = 18;
    d[1] = TYPE_DEVICE;
    d[17] = configurations;
    d
}

/// A configuration descriptor with @value, holding @body, its wTotalLength right.
fn config(value: u8, body: &[u8]) -> Vec<u8> {
    let total = (9 + body.len()) as u16;
    let mut d = vec![9, TYPE_CONFIGURATION];
    d.extend_from_slice(&total.to_le_bytes());
    d.extend_from_slice(&[1, value, 0, 0x80, 50]);
    d.extend_from_slice(body);
    d
}

fn interface(number: u8, alt: u8, endpoints: u8, class: [u8; 3]) -> Vec<u8> {
    vec![
        9,
        TYPE_INTERFACE,
        number,
        alt,
        endpoints,
        class[0],
        class[1],
        class[2],
        0,
    ]
}

fn endpoint(address: u8, attributes: u8, max_packet: u16) -> Vec<u8> {
    let mp = max_packet.to_le_bytes();
    vec![7, TYPE_ENDPOINT, address, attributes, mp[0], mp[1], 0]
}

const BOT: [u8; 3] = [CLASS_MASS_STORAGE, SUBCLASS_SCSI, PROTOCOL_BOT];

fn bot_interface(number: u8, alt: u8) -> Vec<u8> {
    [
        interface(number, alt, 2, BOT),
        endpoint(IN, BULK, PACKET),
        endpoint(OUT, BULK, PACKET),
    ]
    .concat()
}

/// A plain stick: one configuration, one BOT interface.
pub(in crate::usb) fn stick() -> Vec<u8> {
    [device(1), config(1, &bot_interface(0, 0))].concat()
}

fn found(number: u8, alt: u8, configuration: u8) -> BotInterface {
    BotInterface {
        configuration,
        interface: number,
        alt_setting: alt,
        bulk_in: Endpoint {
            address: IN,
            max_packet: PACKET,
        },
        bulk_out: Endpoint {
            address: OUT,
            max_packet: PACKET,
        },
    }
}

#[test]
fn usb_descriptors_stick() {
    assert_eq!(find_bot(&stick()), Ok(found(0, 0, 1)));
}

#[test]
fn usb_descriptors_composite_and_skipped_kinds() {
    let body = [
        interface(0, 0, 1, [HID, 1, 1]),
        vec![9, 0x21, 0, 0, 0, 0, 0, 0, 0],
        endpoint(0x83, INTERRUPT, 8),
        interface(1, 0, 2, BOT),
        vec![5, CS_INTERFACE, 0, 0, 0],
        endpoint(IN, BULK, PACKET),
        vec![6, SS_COMPANION, 0, 0, 0, 0],
        endpoint(OUT, BULK, PACKET | 0x1800),
        vec![6, SS_COMPANION, 0, 0, 0, 0],
    ]
    .concat();
    let raw = [device(1), config(3, &body)].concat();
    assert_eq!(find_bot(&raw), Ok(found(1, 0, 3)));
}

#[test]
fn usb_descriptors_bot_next_to_uas() {
    let body = [
        bot_interface(0, 0),
        interface(0, 1, 2, [CLASS_MASS_STORAGE, SUBCLASS_SCSI, UAS]),
        endpoint(0x83, BULK, PACKET),
        endpoint(0x04, BULK, PACKET),
    ]
    .concat();
    let raw = [device(1), config(1, &body)].concat();
    assert_eq!(find_bot(&raw), Ok(found(0, 0, 1)));

    let uas_first = [
        interface(0, 0, 0, [CLASS_MASS_STORAGE, SUBCLASS_SCSI, UAS]),
        bot_interface(0, 1),
    ]
    .concat();
    let raw = [device(1), config(1, &uas_first)].concat();
    assert_eq!(find_bot(&raw), Ok(found(0, 1, 1)));
}

/// A BOT interface in a second configuration, or in the first of two: refused, as usbfs claims
/// an interface of the active configuration (review-goal5 finding 5).
#[test]
fn usb_descriptors_several_configurations() {
    let second = [
        device(2),
        config(1, &interface(0, 0, 0, [HID, 0, 0])),
        config(2, &bot_interface(0, 0)),
    ]
    .concat();
    assert_eq!(
        find_bot(&second),
        Err(DescriptorError::Configurations { count: 2 })
    );
    let first = [
        device(2),
        config(1, &bot_interface(0, 0)),
        config(2, &interface(0, 0, 0, [HID, 0, 0])),
    ]
    .concat();
    assert_eq!(
        find_bot(&first),
        Err(DescriptorError::Configurations { count: 2 })
    );
    let mut raw = stick();
    raw[17] = u8::MAX;
    let e = find_bot(&raw).unwrap_err();
    assert_eq!(e, DescriptorError::Configurations { count: u8::MAX });
    assert!(e.to_string().contains("255 configurations"), "{e}");
}

#[test]
fn usb_descriptors_not_bot() {
    let hid = [device(1), config(1, &interface(0, 0, 0, [HID, 0, 0]))].concat();
    assert_eq!(find_bot(&hid), Err(DescriptorError::NoMassStorage));

    let uas = [
        device(1),
        config(
            1,
            &interface(0, 0, 0, [CLASS_MASS_STORAGE, SUBCLASS_SCSI, UAS]),
        ),
    ]
    .concat();
    assert_eq!(
        find_bot(&uas),
        Err(DescriptorError::Unsupported {
            subclass: SUBCLASS_SCSI,
            protocol: UAS
        })
    );
    let body = [
        interface(0, 0, 0, [CLASS_MASS_STORAGE, 0x04, 0x00]),
        interface(1, 0, 0, [CLASS_MASS_STORAGE, 0x01, 0x50]),
    ]
    .concat();
    let raw = [device(1), config(1, &body)].concat();
    assert_eq!(
        find_bot(&raw),
        Err(DescriptorError::Unsupported {
            subclass: 0x04,
            protocol: 0x00
        })
    );
    assert!(
        DescriptorError::Unsupported {
            subclass: 0x04,
            protocol: 0x00
        }
        .to_string()
        .contains("0x04")
    );
    let none = [device(1), config(1, &[])].concat();
    assert_eq!(find_bot(&none), Err(DescriptorError::NoMassStorage));
}

#[test]
fn usb_descriptors_every_truncation_refused() {
    let raw = stick();
    for len in 0..raw.len() {
        assert!(find_bot(&raw[..len]).is_err(), "{len} bytes");
    }
}

#[test]
fn usb_descriptors_heads() {
    assert_eq!(
        find_bot(&[]),
        Err(DescriptorError::Truncated {
            at: 0,
            needed: 2,
            got: 0
        })
    );
    let mut raw = stick();
    raw[1] = TYPE_CONFIGURATION;
    assert_eq!(
        find_bot(&raw),
        Err(DescriptorError::Type {
            at: 0,
            expected: TYPE_DEVICE,
            found: TYPE_CONFIGURATION
        })
    );
    let mut raw = stick();
    raw[0] = 17;
    assert!(matches!(
        find_bot(&raw),
        Err(DescriptorError::Length { at: 0, len: 17, .. })
    ));
    let mut raw = stick();
    raw[17] = 0;
    assert_eq!(find_bot(&raw), Err(DescriptorError::NoConfiguration));
    // the one configuration declared and missing
    let raw = device(1);
    assert_eq!(
        find_bot(&raw),
        Err(DescriptorError::Truncated {
            at: 18,
            needed: 2,
            got: 0
        })
    );
    let mut raw = stick();
    raw[19] = TYPE_INTERFACE;
    assert_eq!(
        find_bot(&raw),
        Err(DescriptorError::Type {
            at: 18,
            expected: TYPE_CONFIGURATION,
            found: TYPE_INTERFACE
        })
    );
}

#[test]
fn usb_descriptors_lengths() {
    // a bLength of 0 or 1 inside a configuration: never an endless walk
    for len in [0, 1] {
        let body = [vec![len, CS_INTERFACE], bot_interface(0, 0)].concat();
        let raw = [device(1), config(1, &body)].concat();
        assert!(
            matches!(find_bot(&raw), Err(DescriptorError::Length { at: 27, .. })),
            "bLength {len}"
        );
    }
    // a descriptor running past its configuration's wTotalLength
    let mut raw = stick();
    raw[27 + 9 + 7] = 200;
    assert!(matches!(
        find_bot(&raw),
        Err(DescriptorError::Truncated { at: 43, .. })
    ));
    // wTotalLength below the configuration's own 9 bytes, and past the end
    let mut raw = stick();
    raw[20..22].copy_from_slice(&8u16.to_le_bytes());
    assert_eq!(
        find_bot(&raw),
        Err(DescriptorError::TotalLength { at: 18, total: 8 })
    );
    let mut raw = stick();
    raw[20..22].copy_from_slice(&u16::MAX.to_le_bytes());
    assert!(matches!(
        find_bot(&raw),
        Err(DescriptorError::Truncated {
            at: 18,
            needed: 65535,
            ..
        })
    ));
    // short interface and endpoint descriptors
    let body = [vec![8, TYPE_INTERFACE, 0, 0, 2, 8, 6, 0x50]].concat();
    let raw = [device(1), config(1, &body)].concat();
    assert!(matches!(
        find_bot(&raw),
        Err(DescriptorError::Length {
            kind: "interface",
            len: 8,
            ..
        })
    ));
    let body = [
        interface(0, 0, 1, BOT),
        vec![6, TYPE_ENDPOINT, IN, BULK, 0, 2],
    ]
    .concat();
    let raw = [device(1), config(1, &body)].concat();
    assert!(matches!(
        find_bot(&raw),
        Err(DescriptorError::Length {
            kind: "endpoint",
            len: 6,
            ..
        })
    ));
}

#[test]
fn usb_descriptors_endpoints() {
    let raw_of = |body: Vec<u8>| [device(1), config(1, &body)].concat();
    let why = |raw: &[u8]| match find_bot(raw) {
        Err(DescriptorError::Endpoints { why, .. }) => why,
        other => panic!("{other:?}"),
    };

    let stray = raw_of([endpoint(IN, BULK, PACKET), bot_interface(0, 0)].concat());
    assert_eq!(
        find_bot(&stray),
        Err(DescriptorError::StrayEndpoint { at: 27 })
    );

    let count = raw_of([interface(0, 0, 3, BOT), endpoint(IN, BULK, PACKET)].concat());
    assert_eq!(
        find_bot(&count),
        Err(DescriptorError::EndpointCount {
            interface: 0,
            alt: 0,
            declared: 3,
            found: 1
        })
    );

    let two_in = raw_of(
        [
            interface(0, 0, 2, BOT),
            endpoint(IN, BULK, PACKET),
            endpoint(0x83, BULK, PACKET),
        ]
        .concat(),
    );
    assert_eq!(why(&two_in), "two bulk IN endpoints");
    let two_out = raw_of(
        [
            interface(0, 0, 3, BOT),
            endpoint(IN, BULK, PACKET),
            endpoint(OUT, BULK, PACKET),
            endpoint(0x04, BULK, PACKET),
        ]
        .concat(),
    );
    assert_eq!(why(&two_out), "two bulk OUT endpoints");
    let no_out = raw_of(
        [
            interface(0, 0, 2, BOT),
            endpoint(IN, BULK, PACKET),
            endpoint(OUT, INTERRUPT, PACKET),
        ]
        .concat(),
    );
    assert_eq!(why(&no_out), "no bulk OUT endpoint");
    let no_in = raw_of([interface(0, 0, 1, BOT), endpoint(OUT, BULK, PACKET)].concat());
    assert_eq!(why(&no_in), "no bulk IN endpoint");
    let zero = raw_of(
        [
            interface(0, 0, 2, BOT),
            endpoint(0x80, BULK, PACKET),
            endpoint(OUT, BULK, PACKET),
        ]
        .concat(),
    );
    assert_eq!(why(&zero), "a bulk endpoint numbered 0");
    let empty = raw_of(
        [
            interface(0, 0, 2, BOT),
            endpoint(IN, BULK, 0x1800),
            endpoint(OUT, BULK, PACKET),
        ]
        .concat(),
    );
    assert_eq!(why(&empty), "a bulk endpoint with a packet size of 0");
    assert!(
        !DescriptorError::StrayEndpoint { at: 1 }
            .to_string()
            .is_empty()
    );
}

/// Every byte of a stick's descriptors set to every value: an answer or an error, never a panic.
#[test]
fn usb_descriptors_every_byte_every_value() {
    let raw = stick();
    for i in 0..raw.len() {
        for v in 0..=u8::MAX {
            let mut hostile = raw.clone();
            hostile[i] = v;
            if let Err(e) = find_bot(&hostile) {
                assert!(!e.to_string().is_empty());
            }
        }
    }
}
