# HANDOFF

Current state only, at most 60 lines (AGENTS.md section 10). History is in
[docs/agents/devlog.md](docs/agents/devlog.md).

## State: goal 4 review, fix sessions A, I, B, C, D and F done
- Session goal4-fix-f (2026-12-19): findings 31, 33-40 of [review-goal4.md](docs/agents/review-goal4.md),
  `scripts/`. 937e453, 70ca0ca: `lib.sh` `scratch_dir` (`realpath -m`, a component below `$ABFS`
  or `/tmp`) guards make-test-image's OUTDIR and the canary's CANARY (31). f27a7f6 lib.sh sourced
  once (33); 2da48e5 ci.sh checks arguments first (34); 156fb54 usage lines, host-smoke's
  `--expect` (35); 0cc9174 a failing `bcachefs list` is the failure (36); 4af013e seccomp-probe-app
  (37, not run: tablet); 34a4c2a keyutils `VERSION` (38); aabaeb9 zlib version checked (39);
  45c79b1 export-patches via a temporary directory (40; tried on a copy: same 9 patches, and a
  failing export leaves the series as it was). No new dependency; patches/ untouched.
- Gates at 70ca0ca: `scripts/lint.sh` ok; `scripts/ci.sh` exit 0, "passed: 7 gates" (log
  `/var/tmp/abfs/logs/ci-goal4-fix-f.log`; host-smoke: 24 zstd extents, 14 dirent nodes). Not run
  on the tablet (brief).
- Session D (17f57a3, 881a2eb, dd829ff, 5a33266, findings 21-24), C (912d002, 0ab4b6d, findings
  17, 19, 20) and B (f7b0276, 988bdf5, findings 8-16; 14 deferred to G11) done.
- Sessions A (d927972, findings 1-7) and I (fb1ace7, 1b67c8e, 0c676ad, finding 42) done.
- Open from the review: 0 must, 5 should, 8 nit, 1 deferred; sessions G, H, J, E, K.
- Earlier, unchanged: pin 66f0d49 proved by ci.sh at 649362d; S4 and the Kotlin-free app proved
  on the tablet at ccaa4a1 (works.md); the tablet has not run the moved pin or d927972.

## For the owner
- **Rule 7 and sourced files (finding 41):** `lib.sh`, `android-env.sh`, `android-toolchain.sh`
  are sourced, so they have no `#!/bin/bash`/`set -euo pipefail`. Options: (a) add to rule 7
  "sourced files: `# shellcheck shell=bash`, an SPDX line and what they set; no shebang or `set`"
  (recommended, a factual correction); (b) leave the contract as it is.
- **Engine errors on Android (finding 18):** the clean fix pumps stderr to logcat inside the
  library, which needs `libc` or `rustix` as a direct dependency of our crate (both already in
  the engine's tree, MIT/Apache-2.0). Accept that dependency, or prefer a log hook in our crates.
- **`Aligned` in the upstream series:** about 240 lines of 0006 with no caller in the engine (D3
  put it there). Upstream's rules say "don't over-engineer". Keep it (D3), or move it to
  `tools/block-source` before the series is offered upstream. No change asked now.
- Still open from before: the new engine dependencies with the pin (bitvec, funty, radium, tap,
  wyz, sum-refinements, pin-init; all permissive, [licences](docs/licences.md)); AGP's Kotlin
  Gradle plugin held at 2.5.0 by a classpath constraint; the app crashes if the library does not
  load; Gradle scripts in Kotlin DSL; "flushes are counted" partly met; the B11 contract change;
  upstream bug (`format` with a passphrase skips `--source`); G15 before any publication; G2.

## Exact next step
Fix session G, `pins in one place` (findings 25, 30, 32, review-goal4.md; `android-build.sh`
proves it). Then H, J, E in the review's order; run `cargo fmt` in `tools/` before committing
Rust. The tablet run of d927972 and of seccomp-probe-app.sh's change only when the owner asks.
Before goal 5: hosted CI and a scheduled canary (G9), the tablet run on the new pin. G20 (move
the read into the engine) waits for the series' offer.
