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

## State: session g5-s3-sim-smoke (S3 of plan-goal5 done)
- **Committed:** 4fa993d host-smoke `--usb BS`, `--usb-gone-after N`, `--usb-recover` (image as
  `Aligned<UsbDisk<UsbSim>>`, device-log summary; usb-sim `unfired()`, `gone()`); f052d03
  host-smoke.sh: every kind through the sim at 512 and 4096, allow-list check, recovery walk,
  unplugged mid-walk; make-test-image.sh kind `usb-stick` (smoke tree + 128 MiB file);
  `docs/usb-stick.md`; 50a66f1 works.md, G23, plan status, choices.md.
- **Ran (dev container, 2026-12-19):** `cd tools && RUSTC_BOOTSTRAP=bcachefs_kernel,bcachefs_errno,bcachefs_vstructs
  cargo test --locked`: 98 passed (host-smoke 14, usb-sim 20, block-source 51); `scripts/lint.sh`
  ok; `scripts/host-smoke.sh` passed (log `/var/tmp/abfs/logs/host-smoke-g5-s3.log`);
  `scripts/ci.sh` on 50a66f1 "passed: 7 gates" (log `/var/tmp/abfs/logs/ci-g5-s3-sim-smoke.log`);
  `scripts/docs-check.sh` ok. No device.

## Exact next step
Session **g5-s4-usbfs** (plan-goal5 S4): `tools/block-source/src/usb/usbfs.rs`, `Transport` over
the dup'd fd (the ioctls of 1.4, errno to error kind, timeouts), interface claim and release,
descriptor read; ioctl numbers and struct sizes checked against the NDK's `linux/usbdevice_fs.h`;
rustix's ioctl API (E3); licences.md if anything changed. Gates `scripts/android-build.sh`,
`scripts/licences.sh`.
