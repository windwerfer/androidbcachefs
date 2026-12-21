// SPDX-License-Identifier: GPL-2.0-only
//! `Usbfs`: the `Transport` of a USB device opened by Android's `UsbDeviceConnection` (or a
//! `/dev/bus/usb` node on Linux), through the usbfs ioctls on our duplicate of its file
//! descriptor (plan-goal5 section 1.4, decision E1). The ioctl numbers and structures are those of
//! `linux/usbdevice_fs.h`; `usb_usbfs_abi_ndk_header` checks them against the NDK's copy.

use std::ffi::{c_int, c_uint, c_void};
use std::fmt;
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::ptr;
use std::time::{Duration, Instant};

use rustix::io::{Errno, fcntl_dupfd_cloexec, pread};
use rustix::ioctl::{Ioctl, IoctlOutput, Opcode, ioctl, opcode};

use super::descriptors::{BotInterface, DescriptorError, find_bot};
use super::{Pipe, TransferError, Transport};

/// `struct usbdevfs_ctrltransfer`.
#[repr(C)]
struct CtrlTransfer {
    request_type: u8,
    request: u8,
    value: u16,
    index: u16,
    length: u16,
    timeout: u32,
    data: *mut c_void,
}

/// `struct usbdevfs_bulktransfer`.
#[repr(C)]
struct BulkTransfer {
    ep: c_uint,
    len: c_uint,
    timeout: c_uint,
    data: *mut c_void,
}

/// `struct usbdevfs_ioctl`: an ioctl for the driver bound to interface @ifno.
#[repr(C)]
struct DriverIoctl {
    ifno: c_int,
    ioctl_code: c_int,
    data: *mut c_void,
}

const GROUP: u8 = b'U';
const USBDEVFS_CONTROL: Opcode = opcode::read_write::<CtrlTransfer>(GROUP, 0);
const USBDEVFS_BULK: Opcode = opcode::read_write::<BulkTransfer>(GROUP, 2);
const USBDEVFS_CLAIMINTERFACE: Opcode = opcode::read::<c_uint>(GROUP, 15);
const USBDEVFS_RELEASEINTERFACE: Opcode = opcode::read::<c_uint>(GROUP, 16);
const USBDEVFS_IOCTL: Opcode = opcode::read_write::<DriverIoctl>(GROUP, 18);
const USBDEVFS_CLEAR_HALT: Opcode = opcode::read::<c_uint>(GROUP, 21);
/// Sent through `USBDEVFS_IOCTL`: unbind the kernel's driver (usb-storage) from the interface.
const USBDEVFS_DISCONNECT: Opcode = opcode::none(GROUP, 22);

/// `bmRequestType` of BOT's class requests: class, to the interface; OUT or IN.
const REQUEST_CLASS_INTERFACE_OUT: u8 = 0x21;
const REQUEST_CLASS_INTERFACE_IN: u8 = 0xA1;
/// BOT 3.1 and 3.2.
const BOT_RESET: u8 = 0xFF;
const BOT_GET_MAX_LUN: u8 = 0xFE;

/// What a read of usbfs can give: the device descriptor and at most `USB_MAXCONFIG` (8,
/// `include/linux/usb.h`) configurations of at most 65535 bytes each.
const MAX_DESCRIPTOR_BYTES: usize = 18 + 8 * u16::MAX as usize;

/// The most one `USBDEVFS_BULK` moves: usbfs fails a larger buffer with `ENOMEM`
/// (`MAX_USBFS_BUFFER_SIZE`, `drivers/usb/core/devio.c`). A multiple of every bulk endpoint's
/// packet size, so only a transfer's last piece can end in a short packet.
const MAX_BULK_BYTES: usize = 16384;

/// A bulk transfer of @len bytes in pieces usbfs takes: @piece(offset, length, time left) moves
/// one, at most `MAX_BULK_BYTES`, and gives the bytes it moved. A short piece ends the transfer;
/// all pieces together get @timeout, measured by @now. The bytes moved.
fn chunked(
    len: usize,
    timeout: Duration,
    now: impl Fn() -> Instant,
    mut piece: impl FnMut(usize, usize, Duration) -> Result<usize, TransferError>,
) -> Result<usize, TransferError> {
    let deadline = now().checked_add(timeout);
    let mut moved = 0;
    loop {
        let want = (len - moved).min(MAX_BULK_BYTES);
        let left = deadline.map_or(timeout, |d| d.saturating_duration_since(now()));
        if moved > 0 && left.is_zero() {
            return Err(TransferError::Timeout);
        }
        let got = piece(moved, want, left)?.min(want);
        moved += got;
        if got < want || moved == len {
            return Ok(moved);
        }
    }
}

/// An ioctl whose argument is a pointer to a @T, answered by the syscall's return value.
struct Request<'a, const OPCODE: Opcode, T> {
    arg: &'a mut T,
}

// SAFETY: the pointer is to a live, exclusively borrowed @T; `call` makes its callers vouch
// that @T is what @OPCODE takes. Every argument may be written by the kernel: mutating.
unsafe impl<const OPCODE: Opcode, T> Ioctl for Request<'_, OPCODE, T> {
    type Output = IoctlOutput;

    const IS_MUTATING: bool = true;

    fn opcode(&self) -> Opcode {
        OPCODE
    }

    fn as_ptr(&mut self) -> *mut c_void {
        ptr::from_mut(self.arg).cast()
    }

    unsafe fn output_from_ptr(out: IoctlOutput, _: *mut c_void) -> rustix::io::Result<IoctlOutput> {
        Ok(out)
    }
}

/// @OPCODE on @fd with @arg; the syscall's return value.
///
/// # Safety
/// @T is the type @OPCODE takes, and every pointer inside @arg is valid for what the kernel
/// does with it while the call lasts.
unsafe fn call<const OPCODE: Opcode, T>(fd: BorrowedFd<'_>, arg: &mut T) -> Result<c_int, Errno> {
    // SAFETY: as this function's own contract.
    unsafe { ioctl(fd, Request::<OPCODE, T> { arg }) }
}

/// A failed transfer's errno as the BOT layer takes it (plan-goal5 section 2.4). A device that is
/// gone gives `ENODEV` from usbfs, or `ESHUTDOWN` for a transfer it cut off; what the tablet gives
/// on an unplug is measured in S5 (G24).
fn transfer_error(e: Errno) -> TransferError {
    match e {
        Errno::PIPE => TransferError::Stall,
        Errno::TIMEDOUT => TransferError::Timeout,
        Errno::NODEV | Errno::SHUTDOWN => TransferError::Gone,
        Errno::ACCESS | Errno::PERM => TransferError::Refused,
        e => TransferError::Os(e.raw_os_error()),
    }
}

/// @timeout in usbfs's milliseconds, at least one: usbfs waits forever on 0.
fn timeout_ms(timeout: Duration) -> u32 {
    u32::try_from(timeout.as_millis())
        .unwrap_or(u32::MAX)
        .max(1)
}

/// @len as a control request's `wLength`; one that does not fit is `EINVAL`, never sent.
fn control_length(len: usize) -> Result<u16, TransferError> {
    u16::try_from(len).map_err(|_| TransferError::Os(Errno::INVAL.raw_os_error()))
}

/// Why a USB device could not be used through usbfs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpenError {
    /// The connection's descriptor could not be duplicated.
    Dup(i32),
    /// Its descriptors could not be read.
    Descriptors(i32),
    /// No Bulk-Only SCSI interface in them.
    Interface(DescriptorError),
    /// The interface is found only as alternate setting @alt, which is not selected (G31).
    AltSetting { interface: u8, alt: u8 },
    /// The kernel's driver could not be unbound from @interface.
    Disconnect { interface: u8, errno: i32 },
    /// @interface could not be claimed.
    Claim { interface: u8, errno: i32 },
}

impl fmt::Display for OpenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let os = |e: &i32| std::io::Error::from_raw_os_error(*e);
        match self {
            OpenError::Dup(e) => {
                write!(f, "duplicating the USB connection's descriptor: {}", os(e))
            }
            OpenError::Descriptors(e) => {
                write!(f, "reading the USB device's descriptors: {}", os(e))
            }
            OpenError::Interface(e) => write!(f, "{e}"),
            OpenError::AltSetting { interface, alt } => write!(
                f,
                "USB interface {interface}: Bulk-Only SCSI only as alternate setting {alt}, \
                 which is not read"
            ),
            OpenError::Disconnect { interface, errno } => write!(
                f,
                "USB interface {interface}: the kernel's driver cannot be unbound: {}",
                os(errno)
            ),
            OpenError::Claim { interface, errno } => write!(
                f,
                "USB interface {interface} cannot be claimed: {}; is another app using the device?",
                os(errno)
            ),
        }
    }
}

impl std::error::Error for OpenError {}

/// The Bulk-Only interface of one USB device, claimed on our own descriptor of it; released and
/// closed when dropped.
#[derive(Debug)]
pub struct Usbfs {
    fd: OwnedFd,
    name: String,
    interface: u8,
    bulk_in: u8,
    bulk_out: u8,
}

impl Usbfs {
    /// The device open on @fd (a `UsbDeviceConnection`'s; the caller keeps it), named @name in
    /// messages: its descriptors read, its Bulk-Only SCSI interface found, the kernel's driver
    /// unbound from it and the interface claimed, all on a duplicate of @fd.
    pub fn open(fd: BorrowedFd<'_>, name: &str) -> Result<Usbfs, OpenError> {
        let fd = fcntl_dupfd_cloexec(fd, 0).map_err(|e| OpenError::Dup(e.raw_os_error()))?;
        let raw =
            read_descriptors(fd.as_fd()).map_err(|e| OpenError::Descriptors(e.raw_os_error()))?;
        let BotInterface {
            interface,
            alt_setting,
            bulk_in,
            bulk_out,
            ..
        } = find_bot(&raw).map_err(OpenError::Interface)?;
        if alt_setting != 0 {
            return Err(OpenError::AltSetting {
                interface,
                alt: alt_setting,
            });
        }
        disconnect_driver(fd.as_fd(), interface).map_err(|e| OpenError::Disconnect {
            interface,
            errno: e.raw_os_error(),
        })?;
        let mut number = c_uint::from(interface);
        // SAFETY: CLAIMINTERFACE takes a pointer to the interface number, an unsigned int.
        unsafe { call::<USBDEVFS_CLAIMINTERFACE, _>(fd.as_fd(), &mut number) }.map_err(|e| {
            OpenError::Claim {
                interface,
                errno: e.raw_os_error(),
            }
        })?;
        eprintln!(
            "{name}: USB interface {interface} claimed, bulk IN {:#04x}, OUT {:#04x}",
            bulk_in.address, bulk_out.address
        );
        Ok(Usbfs {
            fd,
            name: name.to_owned(),
            interface,
            bulk_in: bulk_in.address,
            bulk_out: bulk_out.address,
        })
    }

    /// A bulk transfer of @len bytes at @data on endpoint @ep, in as many `USBDEVFS_BULK` calls
    /// as usbfs needs, within @timeout: the bytes moved.
    ///
    /// # Safety
    /// @data is valid for @len bytes while the call lasts, and writable if @ep is an IN endpoint.
    unsafe fn bulk(
        &self,
        ep: u8,
        data: *mut c_void,
        len: usize,
        timeout: Duration,
    ) -> Result<usize, TransferError> {
        chunked(len, timeout, Instant::now, |offset, n, left| {
            // SAFETY: @offset is at most @len (`chunked`): inside @data or one past its end.
            let piece = unsafe { data.cast::<u8>().add(offset) }.cast();
            // SAFETY: @offset + @n is within @len, so the piece's @n bytes are inside @data.
            unsafe { self.bulk_piece(ep, piece, n, left) }
        })
    }

    /// One `USBDEVFS_BULK` of @len bytes, at most `MAX_BULK_BYTES`, at @data on endpoint @ep: the
    /// bytes moved.
    ///
    /// # Safety
    /// As `bulk`.
    unsafe fn bulk_piece(
        &self,
        ep: u8,
        data: *mut c_void,
        len: usize,
        timeout: Duration,
    ) -> Result<usize, TransferError> {
        let len =
            c_uint::try_from(len).map_err(|_| TransferError::Os(Errno::INVAL.raw_os_error()))?;
        let mut t = BulkTransfer {
            ep: c_uint::from(ep),
            len,
            timeout: timeout_ms(timeout),
            data,
        };
        // SAFETY: BULK takes a usbdevfs_bulktransfer; its data is as this function's contract.
        let n = unsafe { call::<USBDEVFS_BULK, _>(self.fd.as_fd(), &mut t) }
            .map_err(|e| self.failed("bulk transfer", e))?;
        Ok(n as usize)
    }

    /// A class request of BOT to the interface, with @data for its data stage: the bytes moved.
    fn control(
        &self,
        request_type: u8,
        request: u8,
        data: &mut [u8],
        timeout: Duration,
    ) -> Result<usize, TransferError> {
        let mut t = CtrlTransfer {
            request_type,
            request,
            value: 0,
            index: u16::from(self.interface),
            length: control_length(data.len())?,
            timeout: timeout_ms(timeout),
            data: if data.is_empty() {
                ptr::null_mut()
            } else {
                data.as_mut_ptr().cast()
            },
        };
        // SAFETY: CONTROL takes a usbdevfs_ctrltransfer; its data points to @data, `length`
        // bytes, for the call.
        let n = unsafe { call::<USBDEVFS_CONTROL, _>(self.fd.as_fd(), &mut t) }
            .map_err(|e| self.failed("control transfer", e))?;
        Ok(n as usize)
    }

    /// @e of a failed @what as the BOT layer takes it; a gone device's errno is printed, as the
    /// kind does not say which one usbfs gave (G24).
    fn failed(&self, what: &str, e: Errno) -> TransferError {
        let err = transfer_error(e);
        if err == TransferError::Gone {
            eprintln!(
                "{}: {what}: {} (device gone)",
                self.name,
                std::io::Error::from(e)
            );
        }
        err
    }
}

/// The descriptors usbfs gives on a read: from offset 0, whatever was read of @fd before.
fn read_descriptors(fd: BorrowedFd<'_>) -> Result<Vec<u8>, Errno> {
    let mut raw = vec![0; MAX_DESCRIPTOR_BYTES];
    let mut len = 0;
    while len < raw.len() {
        let n = pread(fd, &mut raw[len..], len as u64)?;
        if n == 0 {
            break;
        }
        len += n;
    }
    raw.truncate(len);
    Ok(raw)
}

/// Unbinds the kernel's driver from @interface; none bound (`ENODATA`) is fine.
fn disconnect_driver(fd: BorrowedFd<'_>, interface: u8) -> Result<(), Errno> {
    let mut request = DriverIoctl {
        ifno: c_int::from(interface),
        // the code fits: group and number in the low 16 bits, no size or direction
        ioctl_code: USBDEVFS_DISCONNECT as c_int,
        data: ptr::null_mut(),
    };
    // SAFETY: IOCTL takes a usbdevfs_ioctl; DISCONNECT takes no data, so a null pointer.
    match unsafe { call::<USBDEVFS_IOCTL, _>(fd, &mut request) } {
        Ok(_) | Err(Errno::NODATA) => Ok(()),
        Err(e) => Err(e),
    }
}

impl Transport for Usbfs {
    fn bulk_in(&mut self, buf: &mut [u8], timeout: Duration) -> Result<usize, TransferError> {
        // SAFETY: @buf is ours, writable, for the call.
        unsafe { self.bulk(self.bulk_in, buf.as_mut_ptr().cast(), buf.len(), timeout) }
    }

    fn bulk_out(&mut self, data: &[u8], timeout: Duration) -> Result<usize, TransferError> {
        // SAFETY: @data lives for the call; an OUT endpoint's buffer is only read.
        unsafe {
            self.bulk(
                self.bulk_out,
                data.as_ptr().cast_mut().cast(),
                data.len(),
                timeout,
            )
        }
    }

    fn clear_halt(&mut self, pipe: Pipe) -> Result<(), TransferError> {
        let mut ep = c_uint::from(match pipe {
            Pipe::In => self.bulk_in,
            Pipe::Out => self.bulk_out,
        });
        // SAFETY: CLEAR_HALT takes a pointer to the endpoint address, an unsigned int.
        unsafe { call::<USBDEVFS_CLEAR_HALT, _>(self.fd.as_fd(), &mut ep) }
            .map_err(|e| self.failed("clear halt", e))?;
        Ok(())
    }

    fn reset(&mut self, timeout: Duration) -> Result<(), TransferError> {
        self.control(REQUEST_CLASS_INTERFACE_OUT, BOT_RESET, &mut [], timeout)?;
        Ok(())
    }

    fn get_max_lun(&mut self, timeout: Duration) -> Result<Option<u8>, TransferError> {
        let mut lun = [0];
        let n = self.control(
            REQUEST_CLASS_INTERFACE_IN,
            BOT_GET_MAX_LUN,
            &mut lun,
            timeout,
        )?;
        Ok((n > 0).then_some(lun[0]))
    }
}

impl Drop for Usbfs {
    fn drop(&mut self) {
        let mut number = c_uint::from(self.interface);
        // SAFETY: RELEASEINTERFACE takes a pointer to the interface number, an unsigned int.
        if let Err(e) =
            unsafe { call::<USBDEVFS_RELEASEINTERFACE, _>(self.fd.as_fd(), &mut number) }
        {
            eprintln!(
                "{}: releasing USB interface {}: {}",
                self.name,
                self.interface,
                std::io::Error::from(e)
            );
        }
    }
}

#[cfg(test)]
mod tests;
