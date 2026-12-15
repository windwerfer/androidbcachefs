# Roadmap

Goals as checkable gates, in order. A goal is met when its gate has run and passed, recorded in
[docs/works.md](docs/works.md) with the command. Only these goals; nothing that needs root, and no
long shots. No time estimates.

## Goals

### 1. The engine compiles for Android
- [x] `scripts/android-check.sh` exits 0: bcachefs-kernel type-checks for `aarch64-linux-android`
  (API 29, NDK r27c). Met 2026-12-15, the first run of the script as a whole; its steps passed
  one by one on 2026-12-14 ([works](docs/works.md)).

### Before goal 2: CI and an upstream canary
- [ ] CI runs the gates of [AGENTS.md](AGENTS.md#3-gates) on every push.
- [ ] A canary builds against upstream's newest commit and warns; it does not fail the build
  ([gaps](docs/gaps.md) G9).

### 2. Host smoke test
- [ ] On the host, list a directory of a bcachefs image file through the
  [block-source](docs/contracts/block-source.md) trait (needs G10).

### 3. Android smoke test
- [ ] The same in an app on the owner's tablet over adb, from an image file. No emulator.
- [ ] It includes the two Android patches of G1: `blkdev.rs` takes synchronous IO without trying
  `IoUring::new`; `request_key` in `keyring.rs` returns ENOKEY without calling `keyctl` (and
  `revoke_key` in `checksum.rs` is covered); the app passes keys directly. They are proven by
  this test, not separately.

### 4. Code-quality review
- [ ] Only after goals 2 and 3 pass: a dedicated review session against
  [docs/contracts/code-quality.md](docs/contracts/code-quality.md). Findings are recorded and fixed
  in small briefs.

### 5. USB OTG read-only MVP
- [ ] A normal app reads a bcachefs USB OTG disk through the Android USB host API (SCSI over USB
  bulk, in Rust) and shows it to other apps through the
  [DocumentsProvider](docs/contracts/documents-provider.md), read-only.

## Measured sessions

Real numbers only, from the gated logs (UTC). The manager adds a row after each session.

| date | session | minutes | quota used | result |
|---|---|---|---|---|
| 2026-12-14 | session 1 (engine compiles for Android), about 17:51-18:23 | about 32 | five_hour 0.31 -> 0.48, weekly 0.32 -> 0.33 | stopped at the usage limit, wrapped up |
| 2026-12-14 | seccomp-probe-1, 22:31-22:34 | about 3 | five_hour 0 -> 0.05, weekly 0.35 | exit 0, G1 answered |

Both rows ran on the old Claude account (decision 2026-12-15, quota rule).
