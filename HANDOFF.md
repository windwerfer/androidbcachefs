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

## State: session g5-s2-bot (stopped by the usage limit)
- **Committed:** 29ca903 `tools/block-source/src/usb/descriptors.rs` (+ `descriptors/tests.rs`):
  `find_bot` finds the BOT interface (0x08/0x06/0x50) and its bulk IN/OUT pair in raw usbfs
  descriptors; hostile descriptors are errors; 10 `usb_descriptors` tests pass.
- **Uncommitted, half-done (in the tree, not stashed):**
  - `tools/block-source/src/usb/mod.rs`: `Pipe`, `TransferError` (errno, `From` for
    `SourceError`), the `Transport` trait (bulk in/out, clear halt, reset, GET MAX LUN; RCU auto
    traits as supertraits).
  - `tools/block-source/src/usb/bot.rs`: `Timing` (`LINUX`), `Reply`, `Bot<T>`: exchange, stall
    handling, reset recovery and retry once, REQUEST SENSE, the sense policy (UA 0x28 `Gone` only
    once open), sticky `failed`.
  - `tools/block-source/src/usb/disk.rs` (new): `UsbDisk<T>: BlockRead`, `InitError`, init
    sequence, `TRANSFER_LIMIT_BYTES` (240*512), `SENSE_RETRIES` 5, `READY_RETRIES` 30.
  - `tools/usb-sim/` (new crate: `Cargo.toml`, `src/lib.rs` the sim with faults and the event log,
    `src/tests.rs` the `usb_` tests of every 2.4 row); `tools/Cargo.toml` (member `usb-sim`),
    `tools/Cargo.lock` (its entry only).
  - block-source with these builds and passes clippy; **none of it has been tested yet**.
    `usb-sim/src/tests.rs` does not compile: local bindings `sim`/`disk` shadow the helper
    functions `sim()`/`disk()`.
- **Ran (dev container, 2026-12-19):** `cargo test -p abfs-block-source usb_descriptors` (10
  passed); clippy on block-source clean. Not run: the full tools tests, lint.sh, ci.sh,
  docs-check.

## Exact next step
1. Finish g5-s2-bot from the tree: rename the test helpers in `tools/usb-sim/src/tests.rs`
   (`fn sim` to `new_sim`, `fn disk` to `open_disk`, and their calls), then run `cd tools &&
   RUSTC_BOOTSTRAP=bcachefs_kernel,bcachefs_errno,bcachefs_vstructs cargo test --locked` and fix
   failures. Commit block-source (mod/bot/disk) and usb-sim separately.
2. Then choices.md (Linux basis of the constants, tests in usb-sim not block-source (two crate
   copies), UA 0x28 at open retried, GET MAX LUN failures as 0, residue ignored for delivered
   bytes, `Timing` param), works.md row, G23 status, plan status; lint.sh, ci.sh (log
   `/var/tmp/abfs/logs/ci-g5-s2-bot.log`), docs-check.
3. Then session **g5-s3-sim-smoke** (plan-goal5 S3).
