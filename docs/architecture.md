# Architecture

The map: which part does what, and where its rules are. Promises are in the
[contracts](contracts/README.md), proofs in [works](works.md), shortfalls in [gaps](gaps.md).

## From the stick to another app

```text
file manager, any app
   |  Android's document picker and ContentResolver
Provider.java, ProxyRead.java          one call into Rust per method, no logic
   |  hand-written JNI (jni-sys)       contract: jni-boundary
tools/app/rust (abfs-app)              open volumes, document ids, rows, symlinks, MIME, errors, list of losses
tools/android-glue                     the one engine thread, poison after a panic, logcat, the log kept in memory
tools/fs-read                          opens the engine read-only; stat, directory, bytes, symlink, damage met
   |  the engine (bcachefs-tools at UPSTREAM + patches/)
os/block_source (patches 0006-0009)    contract: block-source; refuses every write
tools/block-source                     FileSource (an image file) or UsbDisk (SCSI over USB bulk)
   |  usbfs ioctls on the UsbDeviceConnection's descriptor
the USB stick
```

`UsbVolumes.java` asks for the USB permission and hands the descriptor to Rust. What the app knows is one snapshot:
each disk with its state (`tools/app/rust/src/state.rs`) and how many files were refused or not completely read (`losses.rs`, kept until the process ends). A disk without bcachefs is
named by a few marks at its start (`foreign.rs`). `report.rs` puts the disks, the newest lines of the log and the versions into the
text of a report, which a page of the app shows and Android's share sheet takes.

**The screens** (ROADMAP goal 6; written, never run on a device): `MainActivity.java` shows `UiView.java`, whose render thread calls
`tools/app/rust/src/view.rs`: it checks touches and window, decides when a frame is due, and paints with OpenGL ES (`view/gl.rs`) in
the device's font. `screen.rs` copies the snapshot for `tools/ui`, which draws it and answers with what was pressed, without the
engine; what only Android can do (the file browser, the share sheet) goes to `MainActivity` as text. The settings are in `settings.rs` and a
small file in the app's own directory. If drawing fails, `MainActivity` shows the plain status text instead, and the engine goes on.

**The notifications** (plan-damage D9; written, never run on a device): `notices.rs` says from the snapshot which of two is due, with which words. A
thread of `DiskService.java` waits for that and shows it: one for the open disks, which belongs to a service that keeps the process, and one that
leads to the warning when a file was refused while another app is in front.

## The parts

| Part | Role |
|---|---|
| `UPSTREAM`, `patches/` | the pinned engine commit and our whole change to it. `scripts/apply-patches.sh` builds the git-ignored clone `bcachefs-tools/` from them, `scripts/export-patches.sh` writes the series back. What is not exported is not saved |
| `third_party/linux-keyutils` | one crate with one change for Android (patch 0001 points at it) |
| `tools/` | one cargo workspace, separate from the engine's: all our Rust, and the two Gradle projects |
| `tools/app/` | the product: package `org.androidbcachefs`. `src/debug/java/` holds test entry points that release builds do not have |
| `tools/android-smoke/` | the engine smoke test as a small app of its own; no model for the product |
| `tools/host-smoke`, `tools/smoke-walk` | the same read on Linux, and the walk both smoke tests share |
| `tools/usb-sim` | a USB stick in software with scheduled faults; tests only |
| `tools/ui`, `tools/ui-sim` | the screens and all their texts, without the engine; and what draws, presses and pictures them on a computer, tests only |
| `tools/unicode-general-category` | our stand-in for a crate egui asks for ([licences](licences.md)) |
| `scripts/` | every gate and build; all downloads pinned by sha256; output below `/var/tmp/abfs` |

## What shapes the design

- **Read-only is enforced at several layers**: the engine's open options, a block source that refuses
  writes, and a USB command allow-list without a write command.
- **One engine thread that never exits.** The engine's RCU needs it ([pitfalls](pitfalls.md)); a panic
  poisons the engine and every later call fails cleanly.
- **Android kills an app for io_uring and keyring calls** ([probe](probes/seccomp.md)); patches 0004 and
  0005 keep the engine off both.
- **Document ids are stable** (`UUID:subvol:inum`), so another app's saved location survives a replug. Open
  files are bound to one plug-in and fail for good after the stick is pulled.
- **Damaged files are only in a place of their own** (`rescue.rs`), a second root with other ids and names that say so, on for
  one plug-in and only on request, by a button at the disk with a warning before it. The normal root never gives them out.

## Siblings

In the parent folder: `winbcachefs` and `macosbcachefs` (the same engine on other systems) and
`bcachefs-test-images` (shared test images; adoption here is on the ROADMAP). Separate projects, each with
its own upstream pin; from here they are read-only.
