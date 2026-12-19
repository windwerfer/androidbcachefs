# HANDOFF

Current state only, at most 60 lines (AGENTS.md section 10). History is in
[docs/agents/devlog.md](docs/agents/devlog.md).

## For the owner
- **Hardware for S5 and S9** (plan-goal5 3.4): format the E12 stick as 3.4 says before S5; OTG
  adapter (data); adb over Wi-Fi. If Android offers to set up or format the stick, decline (G30).
- **Linux constants not re-read:** web access was refused in g5-s2-bot and no kernel tree is
  local, so the transfer limit (usb-storage `max_sectors` 240, scsiglue.c), `SD_TIMEOUT` 30 s and
  `SD_MAX_RETRIES` 5 (sd.h), GET MAX LUN 10 s and reset 5 s (usb-storage transport.c) are from
  memory of Linux's source. A session with a kernel tree or web access should check them.
- Still open from before: CI local only (G9); finding 45 deferred; `Aligned` upstream (D3); minSdk
  in `android-ndk.sh`; AGP's Kotlin Gradle plugin at 2.5.0; the app crashes if the library does not
  load; B11 contract change; upstream `format --source` with a passphrase bug; G15; G2.

## State: session g5-s2b-bot (S2 of plan-goal5 done)
- **Committed:** 447c027 block-source `Transport`, `Bot` (the recovery of plan-goal5 2.4),
  `UsbDisk<T>: BlockRead`; bb4325b `tools/usb-sim` (BOT device in software, faults, CDB log, 20
  `usb_` tests over every row of 2.4) and its workspace entry; ae65e39 works.md, G23, plan status,
  choices.md (constants' Linux basis, tests in usb-sim, UA 0x28 at open, GET MAX LUN as 0, residue).
  The uncommitted work of g5-s2-bot was reviewed and kept; one fix: the sim's in-memory read
  checks `start + len` for overflow. (29ca903 `descriptors.rs` was committed before.)
- **Ran (dev container, 2026-12-19):** `cd tools && RUSTC_BOOTSTRAP=bcachefs_kernel,bcachefs_errno,bcachefs_vstructs
  cargo test --locked`: 97 passed (block-source 51, usb-sim 20); `scripts/lint.sh` ok;
  `scripts/ci.sh` on ae65e39 "passed: 7 gates" (log `/var/tmp/abfs/logs/ci-g5-s2-bot.log`);
  `scripts/docs-check.sh` ok. No device.

## Exact next step
Session **g5-s3-sim-smoke** (plan-goal5 S3): host-smoke reads every image kind through
`Aligned<UsbDisk<UsbSim>>` at 512 and 4096 with manifests equal, the CDB log within the
allow-list, gone mid-walk clean, one walk with stalls and a reset recovery; the stick's tree and
manifest from `make-test-image.sh`; `docs/usb-stick.md`; block-source *Checks* (factual). Gate
`scripts/host-smoke.sh`.
