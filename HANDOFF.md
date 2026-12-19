# HANDOFF

Current state only, at most 60 lines (AGENTS.md section 10). History is in
[docs/agents/devlog.md](docs/agents/devlog.md).

## For the owner
- **Goal 5 is planned: [plan-goal5](docs/agents/plan-goal5.md). Your answers to E1-E13 (its
  section 6) are needed; S1 can start with E1-E4.** In short: E1 the USB fd with ioctls in Rust
  (rec.) vs Java bulk transfers; E2 **contract change** jni-boundary (hand-written JNI, not
  uniffi, whose Android bindings are Kotlin; Rust finds the endpoints; new calls; Android's
  exception types); E3 rustix's ioctl API in block-source; E4 new crates in `tools/`, the app at
  `tools/app/`; E5 proxy fd for `openDocument`; E6 whole-disk sticks only (partitions G27); E7
  **contract change** documents-provider (symlinks exact, MIME in Rust); E8 about four Java files;
  E9 no egui in the MVP; E10 no foreground service (G29); E11 a debug image root; E12 a decision
  naming your test stick; E13 a review session before goal 5 is met.
- **Hardware for S5 and S9** (plan section 3.4): a USB stick to erase (8-64 GB), a USB-C OTG
  adapter (data), adb over Wi-Fi on the tablet (the stick takes the port), the stick made on a
  Linux PC with the CLI at the pin (`wipefs`, `bcachefs format --source`): your action, not a
  session's. If Android offers to set up or format the stick, decline (G30).
- Still open from before: CI is local only (G9); finding 45 deferred to the upstream offer;
  finding 18 (stderr pump) and other changes not run on the tablet; `Aligned` in the upstream
  series (D3); minSdk in `android-ndk.sh`; engine dependencies with the pin (licences.md); AGP's
  Kotlin Gradle plugin held at 2.5.0; the app crashes if the library does not load; Gradle scripts
  in Kotlin DSL; "flushes are counted" partly met; the B11 contract change; upstream bug (`format`
  with a passphrase skips `--source`); G15 before any publication; G2.

## State: session goal5-plan
- **Committed:** 2b0732e: `docs/agents/plan-goal5.md` and gaps G23-G32; then the devlog and this
  file. Docs only: no code, `bcachefs-tools/`, `patches/`, `docs/contracts/` untouched; no device.
- **Ran (dev container, 2026-12-19):** `scripts/docs-check.sh` ok. No other gate: nothing that a
  gate builds changed (ci.sh last "passed: 7 gates" at d76d41d).
- **Uncommitted:** nothing (`git status` clean apart from `tools/target/`).

## Exact next step
1. Owner: answer E1-E13 of plan-goal5 section 6 (at least E1-E4 for S1).
2. Then session **g5-s1-scsi** (plan section 5, S1): (A) record the answers in decisions.md as
   given; (B) `tools/block-source/src/usb/` codec: SCSI command enum with the allow-list of
   section 2.2, CDB bytes, CBW/CSW encode and checked decode, INQUIRY, capacity and sense parsing,
   pure functions with `usb_` tests. Gate: `cd tools && cargo test --locked`, `scripts/ci.sh`.
3. Rerun `scripts/upstream-canary.sh` when upstream moves past 66f0d49. Tablet runs only when the
   owner asks.
