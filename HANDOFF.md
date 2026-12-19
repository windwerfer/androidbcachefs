# HANDOFF

Current state only, at most 60 lines (AGENTS.md section 10). History is in
[docs/agents/devlog.md](docs/agents/devlog.md).

## For the owner
- **Goal 4 is complete.** Review-goal4 open: 0 must, 0 should, 1 nit (finding 45, deferred to
  the upstream offer, session K).
- **Finding 18 (G22) done, not run on the tablet:** the library now sends its process's stderr
  to logcat (tag `abfs-smoke`, lines prefixed `stderr: `, priority warn). `rustix` 1.1.4 is a
  direct dependency on Android only (feature `stdio`); it was already in the lock and the .so: no
  new crate, still 68 in the .so. The pipe is `std::io::pipe`. A tablet run shows it working
  only when you ask for one.
- **`Aligned` in the upstream series:** about 240 lines of 0006 with no caller in the engine
  (D3). Keep it, or move it to `tools/block-source` before the series is offered upstream.
- Still open from before: minSdk set in `android-ndk.sh` (finding 25, choices.md); the new
  engine dependencies with the pin (licences.md); AGP's Kotlin Gradle plugin held at 2.5.0; the
  app crashes if the library does not load; Gradle scripts in Kotlin DSL; "flushes are counted"
  partly met; the B11 contract change; upstream bug (`format` with a passphrase skips
  `--source`); G15 before any publication; G2.

## State: session goal4-fix-e
- **Committed:** 981a411 (gap G22), 7610fde (the stderr pump in
  `tools/android-smoke/rust/src/lib.rs`, Cargo.toml, Cargo.lock: one dependency edge,
  licences.md), e6f70b9 (review-goal4 18 fixed, G22 closed, ROADMAP goal 4 checked), d76d41d
  (set-up order: a failed set-up logs one line and restores stderr), and the devlog.
- **Uncommitted:** nothing (`git status` clean apart from `tools/target/`). bcachefs-tools/,
  patches/ and docs/contracts/ untouched.
- **Ran (dev container, 2026-12-19):** tools `cargo test --locked` ok (android-smoke 9 tests,
  5 new for the line splitting); `scripts/lint.sh` ok; `scripts/android-build.sh` ok, no warning
  from our crate; `scripts/ci.sh` on d76d41d "passed: 7 gates", exit 0 (log
  `ci-goal4-fix-e.log`; a first run on e6f70b9 was stopped by me after 3 gates, because I
  changed the tree under it); `scripts/docs-check.sh` ok.
- The brief named the tag `androidbcachefs`; the library's tag is `abfs-smoke`
  (`scripts/android-smoke.sh` filters on it), so the stderr lines use that.

## Exact next step
1. Goal 5 plan session: a USB mass storage block source in Rust (SCSI over USB bulk, a
   `BlockSource` behind the Android USB host API), minimal Java for the USB permission, then the
   DocumentsProvider; egui later. Plan first, as a brief with gap ids; "Before goal 5" (CI, the
   upstream canary) is ordered before it in ROADMAP.md: the owner says which comes first.
2. The tablet runs (d927972, 0c4b277, seccomp-probe changes, the stderr pump) only when the owner
   asks.
