// SPDX-License-Identifier: GPL-2.0-only

use super::*;
use std::fs::File;
use std::io::{Read, Write};
use std::mem::{offset_of, size_of};
use std::process::{Command, Stdio};

use crate::file::tests::Scratch;
use crate::usb::descriptors::tests::stick;

#[test]
fn usb_usbfs_errno_kinds() {
    let kinds = [
        (Errno::PIPE, TransferError::Stall),
        (Errno::TIMEDOUT, TransferError::Timeout),
        (Errno::NODEV, TransferError::Gone),
        (Errno::SHUTDOWN, TransferError::Gone),
        (Errno::ACCESS, TransferError::Refused),
        (Errno::PERM, TransferError::Refused),
        (Errno::PROTO, TransferError::Os(Errno::PROTO.raw_os_error())),
    ];
    for (errno, kind) in kinds {
        assert_eq!(transfer_error(errno), kind, "{errno:?}");
    }
}

#[test]
fn usb_usbfs_timeout_never_zero() {
    assert_eq!(timeout_ms(Duration::ZERO), 1);
    assert_eq!(timeout_ms(Duration::from_micros(500)), 1);
    assert_eq!(timeout_ms(Duration::from_secs(30)), 30_000);
    assert_eq!(timeout_ms(Duration::from_secs(u64::MAX)), u32::MAX);
}

/// A regular file holding a stick's descriptors is read from offset 0 wherever its offset is,
/// the interface is found, and the first ioctl fails: it is no usbfs node.
#[test]
fn usb_usbfs_open_not_usbfs() {
    let scratch = Scratch::new("usbfs-not-usbfs", &stick());
    let mut file = File::open(&scratch.0).expect("the scratch file");
    file.read_to_end(&mut Vec::new())
        .expect("reading it to its end");
    let err = Usbfs::open(file.as_fd(), "usb:test").unwrap_err();
    assert_eq!(
        err,
        OpenError::Disconnect {
            interface: 0,
            errno: Errno::NOTTY.raw_os_error()
        }
    );
    let mut rest = Vec::new();
    file.read_to_end(&mut rest)
        .expect("the caller's descriptor still open");
    assert!(rest.is_empty(), "the caller's offset is not moved");
}

#[test]
fn usb_usbfs_open_no_interface() {
    let scratch = Scratch::new("usbfs-empty", &[]);
    let file = File::open(&scratch.0).expect("the scratch file");
    let err = Usbfs::open(file.as_fd(), "usb:test").unwrap_err();
    assert!(
        matches!(
            err,
            OpenError::Interface(DescriptorError::Truncated { at: 0, .. })
        ),
        "{err}"
    );
}

/// The C checks of our ioctl numbers and structures against `linux/usbdevice_fs.h`.
fn abi_checks() -> String {
    let opcodes = [
        ("USBDEVFS_CONTROL", USBDEVFS_CONTROL),
        ("USBDEVFS_BULK", USBDEVFS_BULK),
        ("USBDEVFS_CLAIMINTERFACE", USBDEVFS_CLAIMINTERFACE),
        ("USBDEVFS_RELEASEINTERFACE", USBDEVFS_RELEASEINTERFACE),
        ("USBDEVFS_IOCTL", USBDEVFS_IOCTL),
        ("USBDEVFS_CLEAR_HALT", USBDEVFS_CLEAR_HALT),
        ("USBDEVFS_DISCONNECT", USBDEVFS_DISCONNECT),
    ];
    let sizes = [
        ("usbdevfs_ctrltransfer", size_of::<CtrlTransfer>()),
        ("usbdevfs_bulktransfer", size_of::<BulkTransfer>()),
        ("usbdevfs_ioctl", size_of::<DriverIoctl>()),
    ];
    let offsets = [
        (
            "usbdevfs_ctrltransfer",
            "bRequestType",
            offset_of!(CtrlTransfer, request_type),
        ),
        (
            "usbdevfs_ctrltransfer",
            "bRequest",
            offset_of!(CtrlTransfer, request),
        ),
        (
            "usbdevfs_ctrltransfer",
            "wValue",
            offset_of!(CtrlTransfer, value),
        ),
        (
            "usbdevfs_ctrltransfer",
            "wIndex",
            offset_of!(CtrlTransfer, index),
        ),
        (
            "usbdevfs_ctrltransfer",
            "wLength",
            offset_of!(CtrlTransfer, length),
        ),
        (
            "usbdevfs_ctrltransfer",
            "timeout",
            offset_of!(CtrlTransfer, timeout),
        ),
        (
            "usbdevfs_ctrltransfer",
            "data",
            offset_of!(CtrlTransfer, data),
        ),
        ("usbdevfs_bulktransfer", "ep", offset_of!(BulkTransfer, ep)),
        (
            "usbdevfs_bulktransfer",
            "len",
            offset_of!(BulkTransfer, len),
        ),
        (
            "usbdevfs_bulktransfer",
            "timeout",
            offset_of!(BulkTransfer, timeout),
        ),
        (
            "usbdevfs_bulktransfer",
            "data",
            offset_of!(BulkTransfer, data),
        ),
        ("usbdevfs_ioctl", "ifno", offset_of!(DriverIoctl, ifno)),
        (
            "usbdevfs_ioctl",
            "ioctl_code",
            offset_of!(DriverIoctl, ioctl_code),
        ),
        ("usbdevfs_ioctl", "data", offset_of!(DriverIoctl, data)),
    ];
    let mut c = String::from(
        "#include <stddef.h>\n#include <linux/ioctl.h>\n#include <linux/usbdevice_fs.h>\n",
    );
    for (name, value) in opcodes {
        c += &format!("_Static_assert({name} == {value:#x}u, \"{name}\");\n");
    }
    for (name, size) in sizes {
        c += &format!("_Static_assert(sizeof(struct {name}) == {size}, \"size of {name}\");\n");
    }
    for (name, field, at) in offsets {
        c += &format!(
            "_Static_assert(offsetof(struct {name}, {field}) == {at}, \"{name}.{field}\");\n"
        );
    }
    c
}

/// Whether @source compiles with @cc; its messages printed.
fn compiles(cc: &str, source: &str) -> bool {
    let mut child = Command::new(cc)
        .args(["-fsyntax-only", "-Werror", "-x", "c", "-"])
        .stdin(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap_or_else(|e| panic!("running {cc}: {e}"));
    child
        .stdin
        .take()
        .expect("the compiler's stdin")
        .write_all(source.as_bytes())
        .expect("writing the checks to the compiler");
    let out = child.wait_with_output().expect("waiting for the compiler");
    eprint!("{}", String::from_utf8_lossy(&out.stderr));
    out.status.success()
}

/// Our ioctl numbers and structure layouts, as this host lays them out, against the NDK's header
/// for aarch64-linux-android: both are LP64, with the same ioctl encoding. The NDK's compiler is
/// `CC_aarch64_linux_android` of scripts/android-env.sh; scripts/android-build.sh runs this.
#[test]
#[ignore = "needs the NDK's compiler: scripts/android-build.sh runs it"]
fn usb_usbfs_abi_ndk_header() {
    let cc = std::env::var("CC_aarch64_linux_android")
        .expect("CC_aarch64_linux_android: source scripts/android-env.sh");
    let checks = abi_checks();
    assert!(
        compiles(&cc, &checks),
        "our usbfs ABI differs from the NDK's header"
    );
    let wrong = format!("{checks}_Static_assert(USBDEVFS_BULK == 0, \"a wrong check\");\n");
    assert!(
        !compiles(&cc, &wrong),
        "a wrong check compiled: the checks are not evaluated"
    );
}
