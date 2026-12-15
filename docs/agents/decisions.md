# Decisions

Dated owner decisions, with the reason. Newest first, append-only: an entry is never edited; a new
entry supersedes it and says so. Only the owner (Thomas), or the manager recording his answer, adds
an entry. A session may propose one in HANDOFF.md and stop with `NEED_MANAGER`.

## 2026-12-15: the contracts, first version

Asked for by the structure-1 brief: `docs/contracts/` with code-quality (adapted from winbcachefs,
plus Kotlin rules), block-source, jni-boundary, documents-provider and test-images, all draft. From
now on a contract changes only by an entry here (contracts README, rule 1).

## 2026-12-15: a SIGSYS handler is rejected; the engine does not make the killed calls

Owner decision through the manager, after the probe of 2026-12-14 ([seccomp](../probes/seccomp.md)).
In an app, io_uring and keyring syscalls kill the process with SIGSYS. A handler that turns the kill
into ENOSYS works (the probe shows it) but is rejected: it is installed for the whole app process
and would change what every other library in it sees. Instead, on Android the engine never makes
those calls: `blkdev.rs` takes synchronous IO without trying `IoUring::new`, `keyring.rs`
`request_key` returns ENOKEY without `keyctl` (and `revoke_key` in `checksum.rs` is looked at too),
and the app passes keys directly. The two patches are built and proven in roadmap goal 3 (an app on
the tablet reading an image file), not in a separate test.

## 2026-12-15: quota rule, own Claude account

androidbcachefs runs on its own Claude account (wasserkraftwerk, the default login); winbcachefs
stays on the old account, so the two no longer share a limit. This project uses up to 70% of the five-hour window and 20% of the weekly
quota: a session starts below five_hour 0.60, stops at 0.65, wraps up by 0.70; weekly cap 0.20.
How that maps to `scripts/run-gated.sh`: [claude-loop](claude-loop.md#quota).

## 2026-12-15: licence and distribution

The engine is GPL-2.0, so the APK is too. Store distribution (Play Store or any other) is out of
scope until the owner decides it.

## 2026-12-15: device tests on the owner's tablet, no emulator

Device tests run on Thomas's Lenovo tablet (TB336FU) over adb. No emulator: his computer is too
slow for one. He plugs the tablet in; the adb server runs on his host
(`export ADB_SERVER_SOCKET=tcp:host.containers.internal:5037`).

## 2026-12-15: the founding decisions

Recorded from the structure-1 brief; they held from the start of the project. Where no reason is
given, the brief gave none.

- **Goal and promise.** Read bcachefs on Android from a normal app. The product is read-only. Write
  support is "later, not planned": no document promises it or gives it a phase or a date.
- **Scope.** A normal app reading a USB OTG disk through the Android USB host API. Root, Shizuku,
  FUSE, kernel modules and other filesystems are not goals: no document gives them a stage, a phase
  or a promise. Reason: only real goals, nothing that needs root and no long shots.
- **Engine.** bcachefs-tools userspace (Rust), the upstream commit pinned in `UPSTREAM`. Changes to
  upstream only as a minimal series in `patches/`.
- **Languages.** Rust for the core, the block backends and mass storage (SCSI over USB bulk). Kotlin
  only for the thin Android layer (USB permission, DocumentsProvider, UI), joined over JNI, uniffi
  preferred.
- **Toolchain.** NDK r27c, API 29, `aarch64-linux-android`; the environment is in
  `/var/tmp/abfs/env.sh` (see gap G3).
- **Implementation by Claude only.** Code is written by Claude sessions (Claude Code), briefed and
  reviewed by the manager (Grok); the owner pushes.
- **Repository location.** The repo lives in `~/androidbcachefs` for now (`/workspaces` is
  root-owned, see [pitfalls](../pitfalls.md)).

## 2026-12-14: taken by session android-compile-1

Engineering choices of that session, recorded here when HANDOFF.md was cut down. They stand until
the owner says otherwise.

- linux-keyutils: a fixed copy in `third_party/` (bionic's errno) through `[patch.crates-io]`;
  upstream still had the bug in 0.2.6 and main. See gap G2.
- `pwritev2()`: bionic has it from API 33 only, so patch 0003 does without it; `submit_sync()` does
  an `fdatasync()` after a FUA write anyway.
- The static C libraries are built position-independent: without it liburcu's thread-locals do not
  link into a shared library.
