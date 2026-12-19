# Roadmap

Goals as checkable gates, in order. A goal is met when its gate has run and passed, recorded in
[docs/works.md](docs/works.md) with the command. Only these goals; nothing that needs root, and no
long shots. No time estimates.

## Goals

### 1. The engine compiles for Android
- [x] `scripts/android-check.sh` exits 0: bcachefs-kernel type-checks for `aarch64-linux-android`
  (API 29, NDK r27c). Met 2026-12-15, the first run of the script as a whole; its steps passed
  one by one on 2026-12-14 ([works](docs/works.md)).

### 2. Host smoke test
- [x] On the host, the engine opens a bcachefs image file read-only by path, lists every directory
  and reads every file, symlink and name right; the image is unchanged; hostile copies give an
  error or the right tree. `scripts/host-smoke.sh` exits 0, met 2026-12-15 ([works](docs/works.md)).
- [x] The same through the [block-source](docs/contracts/block-source.md) trait: every image kind
  read through `FileSource` (patches 0006-0008), the same manifest as by path. `scripts/host-smoke.sh`
  exits 0, met 2026-12-18 ([works](docs/works.md)). Android through the trait (G10 S4):
  android-smoke.sh exit 0 on the tablet, 2026-12-19 ([works](docs/works.md)).

### 3. Android smoke test
- [x] The same in an app on the owner's tablet over adb, from an image file, without the hostile
  copies of goal 2 (the app read only the good image). No emulator.
  `scripts/android-smoke.sh` exits 0, twice in a row, met 2026-12-15 on the Lenovo TB336FU,
  Android 16 ([works](docs/works.md)).
- [x] It includes the two Android patches of G1: `blkdev.rs` takes synchronous IO without trying
  `IoUring::new`; `request_key` in `keyring.rs` returns ENOKEY without calling `keyctl` (and
  `revoke_key` in `checksum.rs` is covered); the app passes keys directly. They are proven by
  this test, not separately: patches 0004 and 0005 are in the engine that ran, with no SIGSYS.
  The test image is unencrypted, so 0005's path is built in but not reached.

### 4. Code-quality review
- [x] Only after goals 2 and 3 pass: a dedicated review session against
  [docs/contracts/code-quality.md](docs/contracts/code-quality.md). Findings are recorded and fixed
  in small briefs. Recorded 2026-12-19 in
  [docs/agents/review-goal4.md](docs/agents/review-goal4.md); fixed by 2026-12-19 apart from
  finding 45 (a nit in the patch series), deferred to the upstream offer, and the findings recorded
  as gaps (G11, G21).

### Before goal 5: CI and an upstream canary
Moved here from "before goal 2" by the owner on 2026-12-16 ([decision](docs/agents/decisions.md),
"roadmap order"): goals 2 and 3 were met without it, by waiver. The owner collects data before
contacting upstream; the canary script is built now and runs locally.
- [x] CI runs the gates of [AGENTS.md](AGENTS.md#3-gates). For now the CI is local:
  `scripts/ci.sh` runs the 7 gates that need no device, "passed: 7 gates" at d76d41d on
  2026-12-19 ([works](docs/works.md#ci)). GitHub CI comes once the repository is pushed (owner
  decision 2026-12-16, "CI runner: a local script first").
- [x] A canary builds against upstream's newest commit and warns; it does not fail the build
  ([gaps](docs/gaps.md) G9). `scripts/upstream-canary.sh`, run locally, exit 0 on 2026-12-19
  at e30c4b3: upstream HEAD 66f0d49, 0 commits after the pin
  ([works](docs/works.md#upstream-canary)).

### 5. USB OTG read-only MVP
- [ ] A normal app reads a bcachefs USB OTG disk through the Android USB host API (SCSI over USB
  bulk, in Rust) and shows it to other apps through the
  [DocumentsProvider](docs/contracts/documents-provider.md), read-only.
