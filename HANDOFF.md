# HANDOFF

Current state only, at most 60 lines (AGENTS.md section 10). History is in
[docs/agents/devlog.md](docs/agents/devlog.md).

## State: goal 4 review, fix sessions A (jni-fd) and I (rustfmt) done
- Session goal4-fix-i (2026-12-19): finding 42 of [review-goal4.md](docs/agents/review-goal4.md)
  fixed. fb1ace7: `tools/rustfmt.toml` (defaults, stable options only, edition 2024; reason in
  choices.md). 1b67c8e: `cargo fmt` over the `tools/` workspace members, 8 files, formatting only
  (`bcachefs-tools/` untouched: cargo fmt formats members, not path dependencies). 0c676ad:
  `cargo fmt --check` in `scripts/lint.sh` (seen to fail on misformatted code), the gate text in
  AGENTS.md section 3 and code-quality.md *Gates* (a factual correction, in its history).
- Gates at 0c676ad: `cargo test --locked` in `tools/` (20 tests) ok; `scripts/ci.sh` exit 0,
  "passed: 7 gates" (log `/var/tmp/abfs/logs/ci-goal4-fix-i.log`). Not run on the tablet (brief).
- Session goal4-fix-a: findings 1-7 fixed in d927972 (the must closed).
- Open from the review: 0 must, 9 should, 29 nit; sessions B, C, D, F, G, H, J, E, K.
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
Fix session B, `smoke-walk` (findings 8-16, review-goal4.md; 9 is a gap entry plus a proposal);
run `cargo fmt` in `tools/` before committing, lint.sh now checks it. Then C, D, F, G, H, J, E in
the review's order. The tablet run of d927972 only when the owner asks. Before goal 5: hosted CI and
a scheduled canary (G9), the tablet run on the new pin.
