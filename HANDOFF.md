# HANDOFF

Current state only, at most 60 lines (AGENTS.md section 10). History is in
[docs/agents/devlog.md](docs/agents/devlog.md).

## For the owner
- **E1-E13 recorded** as your approval of all recommendations (decisions.md, 2026-12-19), with
  the E12 test stick: Generic USB flash drive, 60 GB, 122,880,000 blocks of 512 bytes, verified
  empty by you. Formatting it (plan-goal5 section 3.4) is your action before S5; no session
  touches it before S5, and then only to read it.
- **Hardware for S5 and S9** (plan section 3.4): the USB-C OTG adapter (data), adb over Wi-Fi on
  the tablet (the stick takes the port), the stick made on a Linux PC with the CLI at the pin. If
  Android offers to set up or format the stick, decline (G30).
- Still open from before: CI is local only (G9); finding 45 deferred to the upstream offer;
  finding 18 (stderr pump) and other changes not run on the tablet; `Aligned` in the upstream
  series (D3); minSdk in `android-ndk.sh`; engine dependencies with the pin (licences.md); AGP's
  Kotlin Gradle plugin held at 2.5.0; the app crashes if the library does not load; Gradle scripts
  in Kotlin DSL; "flushes are counted" partly met; the B11 contract change; upstream bug (`format`
  with a passphrase skips `--source`); G15 before any publication; G2.

## State: session g5-s1-scsi
- **Committed:** 6835cb7 decisions.md E1-E13 and E12's stick; a99ecc3 `tools/block-source/src/usb/`
  (`mod.rs` `CodecError`, `scsi.rs` the allow-listed `Command`, CDBs, `decode`, INQUIRY, capacity,
  sense; `bot.rs` CBW encode and decode, CSW encode and checked decode), 32 `usb_` tests, G23
  partly fixed, works.md row, plan status; then the devlog and this file. No `unsafe`, no new
  crate, no IO; `docs/contracts/`, `bcachefs-tools/`, `patches/` untouched; no device.
- **Choices (session's own):** `Command::read` picks READ(10) when the start and last LBA fit 32
  bits and the count 16 bits; a CSW with phase error is returned without a residue check (BOT 6.3);
  sense data in descriptor format is accepted though fixed is asked; INQUIRY strings are made
  printable ASCII for logs; `Command::decode` and `Cbw::decode` exist for the simulator of S2 and
  refuse any CDB that `cdb()` would not build. Capacity checks reuse the engine's
  `check_geometry`; a block size above the transfer limit is left to `Aligned::new` (S2).
- **Ran (dev container, 2026-12-19):** `cd tools && RUSTC_BOOTSTRAP=... cargo test --locked`
  (67 passed, 32 `usb_`); clippy on block-source clean; `scripts/ci.sh` at a99ecc3 exit 0,
  "passed: 7 gates" (log `/var/tmp/abfs/logs/ci-g5-s1-scsi.log`); `scripts/docs-check.sh` ok.
- **Uncommitted:** nothing (`git status` clean apart from `tools/target/`).

## Exact next step
1. Session **g5-s2-bot** (plan-goal5 section 5, S2): the `Transport` trait; `UsbDisk<T>: BlockRead`
   with init (GET MAX LUN, INQUIRY with `check_direct_access`, TEST UNIT READY loop, READ CAPACITY
   10 then 16 on `AskSixteen`), reads and the recovery of section 2.4 on the S1 codec;
   `descriptors.rs` (find the BOT interface; hostile descriptors); `tools/usb-sim` (E4) with faults
   and the CDB log (`Cbw::decode`); every row of 2.4 as a test. Name the transfer limit and the
   per-command timeout from Linux's source. Gate: tools tests, lint, `scripts/ci.sh`.
2. Owner: format the E12 stick as plan 3.4 says before S5.
3. Rerun `scripts/upstream-canary.sh` when upstream moves past 66f0d49. Tablet runs only when the
   owner asks.
