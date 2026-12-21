// SPDX-License-Identifier: GPL-2.0-only
//! Finding the Bulk-Only mass-storage interface in a device's raw descriptors (plan-goal5 section
//! 2.1), as usbfs returns them on a `read` of the device's descriptor: the device descriptor, then
//! each configuration descriptor with everything its `wTotalLength` covers (USB 2.0 section 9.6).
//! Every byte is the device's: a descriptor that does not fit, or does not add up, is an error.

use std::fmt;

const TYPE_DEVICE: u8 = 0x01;
const TYPE_CONFIGURATION: u8 = 0x02;
const TYPE_INTERFACE: u8 = 0x04;
const TYPE_ENDPOINT: u8 = 0x05;

const DEVICE_LEN: u8 = 18;
const CONFIGURATION_LEN: u8 = 9;
const INTERFACE_LEN: u8 = 9;
const ENDPOINT_LEN: u8 = 7;
/// `bLength` and `bDescriptorType`, the head of every descriptor.
const HEAD_LEN: usize = 2;

/// Field offsets inside their descriptors.
const DEVICE_NUM_CONFIGURATIONS: usize = 17;
const CONFIGURATION_TOTAL_LENGTH: usize = 2;
const CONFIGURATION_VALUE: usize = 5;
const INTERFACE_NUMBER: usize = 2;
const INTERFACE_ALT_SETTING: usize = 3;
const INTERFACE_NUM_ENDPOINTS: usize = 4;
const INTERFACE_CLASS: usize = 5;
const ENDPOINT_ADDRESS: usize = 2;
const ENDPOINT_ATTRIBUTES: usize = 3;
const ENDPOINT_MAX_PACKET: usize = 4;

/// Mass storage, SCSI transparent command set, Bulk-Only Transport.
pub const CLASS_MASS_STORAGE: u8 = 0x08;
pub const SUBCLASS_SCSI: u8 = 0x06;
pub const PROTOCOL_BOT: u8 = 0x50;

const ENDPOINT_DIR_IN: u8 = 0x80;
const ENDPOINT_NUMBER_MASK: u8 = 0x0F;
const ENDPOINT_TYPE_MASK: u8 = 0x03;
const ENDPOINT_TYPE_BULK: u8 = 0x02;
/// `wMaxPacketSize` bits 0-10: the packet size; bits 11-12 are high-bandwidth extras.
const MAX_PACKET_MASK: u16 = 0x07FF;

/// A bulk endpoint of the interface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Endpoint {
    /// `bEndpointAddress`: the number, and bit 7 set for IN.
    pub address: u8,
    pub max_packet: u16,
}

/// The interface the disk is read through, and its two pipes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BotInterface {
    /// `bConfigurationValue` of the configuration that holds it.
    pub configuration: u8,
    pub interface: u8,
    pub alt_setting: u8,
    pub bulk_in: Endpoint,
    pub bulk_out: Endpoint,
}

/// Why no BOT interface could be taken from the descriptors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DescriptorError {
    /// The bytes end @got bytes after byte @at, inside something @needed bytes long.
    Truncated {
        at: usize,
        needed: usize,
        got: usize,
    },
    /// The @kind descriptor at byte @at says it is @len bytes, below its @min.
    Length {
        at: usize,
        kind: &'static str,
        len: u8,
        min: u8,
    },
    /// Byte @at starts a descriptor of type @found where one of type @expected must be.
    Type { at: usize, expected: u8, found: u8 },
    /// The device has no configuration.
    NoConfiguration,
    /// The device has @count configurations; one is read (G31).
    Configurations { count: u8 },
    /// The configuration at byte @at says it covers @total bytes: less than its own descriptor.
    TotalLength { at: usize, total: u16 },
    /// An endpoint descriptor at byte @at before any interface descriptor.
    StrayEndpoint { at: usize },
    /// The BOT interface @interface (alternate setting @alt) declares @declared endpoints and
    /// @found follow it.
    EndpointCount {
        interface: u8,
        alt: u8,
        declared: u8,
        found: usize,
    },
    /// The BOT interface @interface (alternate setting @alt) does not have one usable bulk IN and
    /// one usable bulk OUT endpoint: @why.
    Endpoints {
        interface: u8,
        alt: u8,
        why: &'static str,
    },
    /// No interface of the mass-storage class.
    NoMassStorage,
    /// Mass-storage interfaces, none of them SCSI over Bulk-Only Transport: the first one's
    /// subclass and protocol (UAS, CBI, UFI, RBC; G31).
    Unsupported { subclass: u8, protocol: u8 },
}

impl fmt::Display for DescriptorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DescriptorError::Truncated { at, needed, got } => write!(
                f,
                "USB descriptors: {got} bytes left at byte {at}, {needed} needed"
            ),
            DescriptorError::Length { at, kind, len, min } => write!(
                f,
                "USB descriptors: {kind} descriptor at byte {at} is {len} bytes, at least {min} needed"
            ),
            DescriptorError::Type {
                at,
                expected,
                found,
            } => write!(
                f,
                "USB descriptors: type {found:#04x} at byte {at}, {expected:#04x} expected"
            ),
            DescriptorError::NoConfiguration => write!(f, "USB descriptors: no configuration"),
            DescriptorError::Configurations { count } => write!(
                f,
                "USB device of {count} configurations: only a device of one configuration is read"
            ),
            DescriptorError::TotalLength { at, total } => write!(
                f,
                "USB descriptors: configuration at byte {at} covers {total} bytes, \
                 less than its own descriptor"
            ),
            DescriptorError::StrayEndpoint { at } => write!(
                f,
                "USB descriptors: endpoint at byte {at} belongs to no interface"
            ),
            DescriptorError::EndpointCount {
                interface,
                alt,
                declared,
                found,
            } => write!(
                f,
                "USB interface {interface} (alternate {alt}): {declared} endpoints declared, \
                 {found} described"
            ),
            DescriptorError::Endpoints {
                interface,
                alt,
                why,
            } => write!(
                f,
                "USB interface {interface} (alternate {alt}): no Bulk-Only endpoint pair: {why}"
            ),
            DescriptorError::NoMassStorage => {
                write!(
                    f,
                    "not a USB mass-storage device: no interface of class 0x08"
                )
            }
            DescriptorError::Unsupported { subclass, protocol } => write!(
                f,
                "USB mass storage of subclass {subclass:#04x}, protocol {protocol:#04x}: \
                 only SCSI over Bulk-Only Transport (0x06, 0x50) is read"
            ),
        }
    }
}

impl std::error::Error for DescriptorError {}

/// The first Bulk-Only SCSI mass-storage interface in @raw (the device descriptor followed by
/// its configuration), in the order the device lists them. A device of several configurations
/// is refused: usbfs claims an interface of the active one, which is not known here.
pub fn find_bot(raw: &[u8]) -> Result<BotInterface, DescriptorError> {
    let device = descriptor(raw, 0)?;
    expect(device, 0, TYPE_DEVICE, "device", DEVICE_LEN)?;
    match device[DEVICE_NUM_CONFIGURATIONS] {
        0 => return Err(DescriptorError::NoConfiguration),
        1 => {}
        count => return Err(DescriptorError::Configurations { count }),
    }
    let at = device.len();
    let total = configuration(raw, at)?;
    let mut other = None;
    scan(raw, at, total, &mut other)?
        .ok_or_else(|| other.unwrap_or(DescriptorError::NoMassStorage))
}

/// The descriptor that starts at byte @at of @raw, by its `bLength`: at least its head, and
/// inside @raw.
fn descriptor(raw: &[u8], at: usize) -> Result<&[u8], DescriptorError> {
    let left = raw.len().saturating_sub(at);
    let truncated = |needed| DescriptorError::Truncated {
        at,
        needed,
        got: left,
    };
    let len = *raw.get(at).ok_or(truncated(HEAD_LEN))?;
    let len = usize::from(len);
    if len < HEAD_LEN {
        // the kind is not known before the type byte; a length below the head is no descriptor
        return Err(DescriptorError::Length {
            at,
            kind: "a",
            len: len as u8,
            min: HEAD_LEN as u8,
        });
    }
    raw.get(at..at + len).ok_or(truncated(len))
}

/// @d, the descriptor at byte @at, is of type @ty and at least @min bytes, the least @kind has.
fn expect(d: &[u8], at: usize, ty: u8, kind: &'static str, min: u8) -> Result<(), DescriptorError> {
    if d[1] != ty {
        return Err(DescriptorError::Type {
            at,
            expected: ty,
            found: d[1],
        });
    }
    if d.len() < usize::from(min) {
        return Err(DescriptorError::Length {
            at,
            kind,
            len: d.len() as u8,
            min,
        });
    }
    Ok(())
}

/// The bytes the configuration descriptor at byte @at covers (`wTotalLength`), all inside @raw.
fn configuration(raw: &[u8], at: usize) -> Result<usize, DescriptorError> {
    let d = descriptor(raw, at)?;
    expect(
        d,
        at,
        TYPE_CONFIGURATION,
        "configuration",
        CONFIGURATION_LEN,
    )?;
    let total = u16::from_le_bytes([
        d[CONFIGURATION_TOTAL_LENGTH],
        d[CONFIGURATION_TOTAL_LENGTH + 1],
    ]);
    if usize::from(total) < d.len() {
        return Err(DescriptorError::TotalLength { at, total });
    }
    let total = usize::from(total);
    let left = raw.len() - at;
    if total > left {
        return Err(DescriptorError::Truncated {
            at,
            needed: total,
            got: left,
        });
    }
    Ok(total)
}

/// An interface descriptor and the endpoints described after it.
struct Interface {
    number: u8,
    alt: u8,
    declared: u8,
    class: [u8; 3],
    endpoints: Vec<(u8, u8, u16)>,
}

/// The configuration of @total bytes at byte @at of @raw, walked descriptor by descriptor: its
/// first BOT interface, if it has one. The first other mass-storage interface seen goes to
/// @other, for the error if it has no BOT one.
fn scan(
    raw: &[u8],
    at: usize,
    total: usize,
    other: &mut Option<DescriptorError>,
) -> Result<Option<BotInterface>, DescriptorError> {
    let config = &raw[..at + total];
    let value = config[at + CONFIGURATION_VALUE];
    let mut pos = at + usize::from(config[at]);
    let mut current: Option<Interface> = None;
    while pos < config.len() {
        let d = descriptor(config, pos)?;
        match d[1] {
            TYPE_INTERFACE => {
                expect(d, pos, TYPE_INTERFACE, "interface", INTERFACE_LEN)?;
                if let Some(bot) = finish(current.take(), value, other)? {
                    return Ok(Some(bot));
                }
                current = Some(Interface {
                    number: d[INTERFACE_NUMBER],
                    alt: d[INTERFACE_ALT_SETTING],
                    declared: d[INTERFACE_NUM_ENDPOINTS],
                    class: [
                        d[INTERFACE_CLASS],
                        d[INTERFACE_CLASS + 1],
                        d[INTERFACE_CLASS + 2],
                    ],
                    endpoints: Vec::new(),
                });
            }
            TYPE_ENDPOINT => {
                expect(d, pos, TYPE_ENDPOINT, "endpoint", ENDPOINT_LEN)?;
                let intf = current
                    .as_mut()
                    .ok_or(DescriptorError::StrayEndpoint { at: pos })?;
                intf.endpoints.push((
                    d[ENDPOINT_ADDRESS],
                    d[ENDPOINT_ATTRIBUTES],
                    u16::from_le_bytes([d[ENDPOINT_MAX_PACKET], d[ENDPOINT_MAX_PACKET + 1]]),
                ));
            }
            // class-specific, association, SuperSpeed companion: not needed to find the pipes
            _ => {}
        }
        pos += d.len();
    }
    finish(current, value, other)
}

/// @intf as the BOT interface of configuration @value, if it is one; a mass-storage interface of
/// another kind is remembered in @other.
fn finish(
    intf: Option<Interface>,
    value: u8,
    other: &mut Option<DescriptorError>,
) -> Result<Option<BotInterface>, DescriptorError> {
    let Some(intf) = intf else {
        return Ok(None);
    };
    let [class, subclass, protocol] = intf.class;
    if class != CLASS_MASS_STORAGE {
        return Ok(None);
    }
    if subclass != SUBCLASS_SCSI || protocol != PROTOCOL_BOT {
        other.get_or_insert(DescriptorError::Unsupported { subclass, protocol });
        return Ok(None);
    }
    if usize::from(intf.declared) != intf.endpoints.len() {
        return Err(DescriptorError::EndpointCount {
            interface: intf.number,
            alt: intf.alt,
            declared: intf.declared,
            found: intf.endpoints.len(),
        });
    }
    let bad = |why| DescriptorError::Endpoints {
        interface: intf.number,
        alt: intf.alt,
        why,
    };
    let mut bulk_in = None;
    let mut bulk_out = None;
    for &(address, attributes, max_packet) in &intf.endpoints {
        if attributes & ENDPOINT_TYPE_MASK != ENDPOINT_TYPE_BULK {
            continue;
        }
        if address & ENDPOINT_NUMBER_MASK == 0 {
            return Err(bad("a bulk endpoint numbered 0"));
        }
        if max_packet & MAX_PACKET_MASK == 0 {
            return Err(bad("a bulk endpoint with a packet size of 0"));
        }
        let (slot, twice) = if address & ENDPOINT_DIR_IN != 0 {
            (&mut bulk_in, "two bulk IN endpoints")
        } else {
            (&mut bulk_out, "two bulk OUT endpoints")
        };
        if slot.is_some() {
            return Err(bad(twice));
        }
        *slot = Some(Endpoint {
            address,
            max_packet: max_packet & MAX_PACKET_MASK,
        });
    }
    match (bulk_in, bulk_out) {
        (Some(bulk_in), Some(bulk_out)) => Ok(Some(BotInterface {
            configuration: value,
            interface: intf.number,
            alt_setting: intf.alt,
            bulk_in,
            bulk_out,
        })),
        (None, _) => Err(bad("no bulk IN endpoint")),
        (_, None) => Err(bad("no bulk OUT endpoint")),
    }
}

#[cfg(test)]
pub(super) mod tests;
