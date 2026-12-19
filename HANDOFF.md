# HANDOFF

Current state only, at most 60 lines (AGENTS.md section 10). History is in
[docs/agents/devlog.md](docs/agents/devlog.md).

## State: goal 4 review, fix session A (jni-fd) done
- Session goal4-fix-a (2026-12-19): findings 1-7 of [review-goal4.md](docs/agents/review-goal4.md)
  fixed in d927972 (`tools/android-smoke/rust/src/lib.rs`, one comment in
  `scripts/android-smoke.sh`). The must is closed: `FileSource::from_fd` runs on the calling
  thread and the job carries the owned source, so a timed-out call can never make the engine
  thread reopen a closed or reused descriptor. Middle panic catch dropped, late result logged,
  `expect` for the source name, `Job` with named fields, the 600 s / 180 s waits name each other,
  the test cleans up. New host test `image_source_outlives_the_callers_descriptor`.
- Gates at d927972's tree: `cargo test --locked` in `tools/` (20 tests) ok;
  `scripts/android-build.sh` exit 0; `scripts/ci.sh` exit 0, "passed: 7 gates"
  (log `/var/tmp/abfs/logs/ci-goal4-fix-a.log`). Not run on the tablet (brief: no device).
- Open from the review: 1 must 0, 10 should, 29 nit; sessions I, B, C, D, F, G, H, J, E, K.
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
Fix session I, `rustfmt` (finding 42, review-goal4.md): a formatter gate for `tools/`, before the
other Rust sessions so their diffs are formatted by the tool. Then B, C, D, F, G, H, J, E in the
review's order. The tablet run of d927972 only when the owner asks. Before goal 5: hosted CI and
a scheduled canary (G9), the tablet run on the new pin.
