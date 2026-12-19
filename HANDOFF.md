# HANDOFF

Current state only, at most 60 lines (AGENTS.md section 10). History is in
[docs/agents/devlog.md](docs/agents/devlog.md).

## For the manager (NEED_MANAGER)
- **block-source.md *Checks*** (plan-goal5 S3 asks for a factual line; the brief forbade touching
  `docs/contracts/`, so not done). Proposed: replace "The USB source's tests come with goal 5."
  by "USB source on the host (goal 5): `UsbDisk` over a simulated BOT device (`tools/usb-sim`),
  every row of the recovery table (`usb_` tests); every image kind through
  `Aligned<UsbDisk<UsbSim>>` at 512 and 4096 bytes, only allow-listed commands, gone mid-walk a
  clean error, a walk with recoveries (`scripts/host-smoke.sh`)." Optional, owner's choice (plan
  6): test-images.md *Real USB disks* to point at `docs/usb-stick.md`.

## For the owner
- **Hardware for S5 and S9** (plan-goal5 3.4): make the E12 stick as `docs/usb-stick.md` says
  before S5 (`--fs_label`, not the plan's `--label`, which labels the device); OTG adapter (data);
  adb over Wi-Fi. If Android offers to set up or format the stick, decline (G30).
- **Linux constants still unverified:** no kernel tree offline in g5-s3-sim-smoke either (choices
  2026-12-19): usb-storage `max_sectors` 240 (scsiglue.c), `SD_TIMEOUT` 30 s and `SD_MAX_RETRIES`
  5 (sd.h), GET MAX LUN 10 s and reset 5 s (transport.c) are recalled values.
- Still open from before: CI local only (G9); finding 45 deferred; `Aligned` upstream (D3); minSdk
  in `android-ndk.sh`; AGP's Kotlin Gradle plugin at 2.5.0; the app crashes if the library does not
  load; B11 contract change; upstream `format --source` with a passphrase bug; G15; G2.

## State: session g5-s4-usbfs (S4 of plan-goal5 done)
- **Committed:** a941399 `tools/block-source/src/usb/usbfs.rs`: `Usbfs: Transport` on a dup of the
  connection's fd (rustix ioctls, E3): descriptors by `pread` from 0, BOT interface found, kernel
  driver unbound, interface claimed (released on drop); bulk, clear halt, BOT reset, GET MAX LUN;
  errno to kind; `android-build.sh` checks ioctl numbers and struct layouts against the NDK's
  `linux/usbdevice_fs.h`; licences.md (rustix now also block-source's); 3b31ca9 works.md, G23,
  plan status, choices.md (alt setting other than 0 refused; driver not rebound on drop).
- **Ran (dev container, 2026-12-19):** `cd tools && RUSTC_BOOTSTRAP=bcachefs_kernel,bcachefs_errno,bcachefs_vstructs
  cargo test --locked`: 102 passed, 1 ignored (the NDK check, run by android-build.sh);
  `scripts/lint.sh` ok; `scripts/android-build.sh` exit 0 (log
  `/var/tmp/abfs/logs/android-build-g5-s4.log`); `scripts/licences.sh` ok (68 crates, no new
  one); `scripts/ci.sh` on a941399 "passed: 7 gates" (log
  `/var/tmp/abfs/logs/ci-g5-s4-usbfs.log`); `scripts/docs-check.sh` ok. No device: `Usbfs` never ran against USB hardware.

## Exact next step
**S5 (g5-s5-usb-tablet) needs the owner** with the tablet and the E12 stick made as
`docs/usb-stick.md` says (OTG adapter, adb over Wi-Fi): not for a session alone. Without the
owner, next is session **g5-s6-fs-read** (plan-goal5 S6): `tools/fs-read` with `open_engine` moved
from smoke-walk, `Volume { label, uuid, stat, read_dir, read_at, read_link }`, smoke-walk's walk
rebuilt on it (manifests unchanged), tests by `FileSource` and `UsbSim`. Gates
`scripts/host-smoke.sh`, tools tests.
