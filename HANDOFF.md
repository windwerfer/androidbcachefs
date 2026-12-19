# HANDOFF

Current state only, at most 60 lines (AGENTS.md section 10). History is in
[docs/agents/devlog.md](docs/agents/devlog.md).

## State: goal 4's review done; findings recorded, none fixed yet
- Session goal4-review (2026-12-19), at 7c825c6, review only (no code, script, build or patch
  change): [review-goal4.md](docs/agents/review-goal4.md), 46 numbered findings against
  [code-quality.md](docs/contracts/code-quality.md), and upstream's rules for patches 0006-0009.
- Counts: **1 must, 11 should, 34 nit**. Per area (must/should/nit): android-smoke Rust 1/1/5,
  smoke-walk 0/2/7, block-source 0/2/2, host-smoke 0/0/4, Java and Gradle 0/1/5, scripts 0/2/9,
  Rust formatting 0/1/0, patches 0/2/2.
- The must (finding 1): the JNI library hands the engine thread a descriptor *number* it does not
  own; after the 600 s reply timeout the number can be closed or reused, and the engine thread
  would read another file (read-only still holds). Breaks jni-boundary *Ownership*.
- Main shoulds: smoke-walk's read-only fd check skips a descriptor on any error (8); the read
  path mirrors the CLI's `read()` with no gap (9); errno values redefined by hand (17); source
  errors go to stderr, which an Android app loses (18); `make-test-image.sh` can `rm -rf`
  `/tmp/` or `$ABFS/` itself (31); pins and NDK paths in several files (25, 32); no rustfmt gate
  (42); SAFETY and name-restating comments in 0006/0007 against upstream's rules (43); bad
  geometry reported as `OutOfRange` with a misleading message (44).
- Gates: `scripts/docs-check.sh` exit 0. ci.sh not rerun (docs only; last pass at 649362d).
- Earlier, unchanged: pin 66f0d49 proved by ci.sh at 649362d; S4 and the Kotlin-free app proved
  on the tablet at ccaa4a1 (works.md); the tablet has not run the moved pin.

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
Fix session A, `jni-fd` (findings 1-7, review-goal4.md): in `tools/android-smoke/rust/src/lib.rs`
make the `FileSource` on the calling thread and send the source (not the fd number) to the
engine thread; drop the redundant `unpoisoned` in `read_image_in`; log a late result. Gates:
`cargo test --locked` in `tools/` (with `RUSTC_BOOTSTRAP` as `scripts/lint.sh`), `scripts/ci.sh`.
Then session I (rustfmt gate), then B, C, D, F, G, H, J, E in the review's order. Before goal 5:
hosted CI and a scheduled canary (G9), the tablet run on the new pin.
