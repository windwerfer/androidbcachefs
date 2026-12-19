# HANDOFF

Current state only, at most 60 lines (AGENTS.md section 10). History is in
[docs/agents/devlog.md](docs/agents/devlog.md).

## State: goal 4 review, fix sessions A, I, B, C, D, F, G and H done
- Session goal4-fix-h (2026-12-19): findings 26-29 of [review-goal4.md](docs/agents/review-goal4.md).
  0c4b277: Java has no `TAG` or `IMAGE`; the status line names no image, the worker thread is
  `abfs-engine-call`; the script's logcat `TAG` names the library's as its owner (26). 6f83ce5:
  `GPL-2.0-only` in the manifest and strings, an SPDX line in `gradle.properties` (28). 753f2f5:
  gap G21 records for goal 5 the second read on a configuration change (27) and the activity
  exported with no permission (29), a line at each place; the export is kept (`am start`).
- Gates at 753f2f5: `scripts/lint.sh` ok; `scripts/ci.sh` exit 0, "passed: 7 gates" (log
  `/var/tmp/abfs/logs/ci-goal4-fix-h.log`; host-smoke: 24 zstd extents). Not run on the tablet (brief).
- Session G (3acbe1d, f3c2df3, 9ebb4b5, 3b20a8a; findings 25, 30, 32) done; ci.sh "passed: 7
  gates" at 3b20a8a. APK minSdk 29, targetSdk 36; a stale `env.sh` fails: rerun `android-ndk.sh`.
- Session F (937e453, 70ca0ca, f27a7f6, 2da48e5, 156fb54, 0cc9174, 4af013e, 34a4c2a, aabaeb9,
  45c79b1; findings 31, 33-40) done; ci.sh "passed: 7 gates" at 70ca0ca.
- Session D (17f57a3, 881a2eb, dd829ff, 5a33266, findings 21-24), C (912d002, 0ab4b6d, findings
  17, 19, 20) and B (f7b0276, 988bdf5, findings 8-16; 14 deferred to G11) done.
- Sessions A (d927972, findings 1-7) and I (fb1ace7, 1b67c8e, 0c676ad, finding 42) done.
- Open from the review: 0 must, 3 should, 3 nit, 1 deferred; sessions J, E, K.
- Earlier, unchanged: pin 66f0d49 proved by ci.sh at 649362d; S4 and the Kotlin-free app proved
  on the tablet at ccaa4a1 (works.md); the tablet has not run the moved pin or d927972.

## For the owner
- **Licence line outside the review (no answer needed):** `tools/seccomp-probe/app/AndroidManifest.xml`
  still says `GPL-2.0` (seccomp-probe was not reviewed; left for a session that touches it).
- **Pins, finding 25 (no answer needed):** minSdk is set in `android-ndk.sh`, not in
  `android-toolchain.sh` as the review suggested: the compiler needs it and that script runs
  without the JDK and SDK downloads (choices.md). Say if you want one file for all three.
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
Fix session J, `patch-style` (findings 43, 44, 46, review-goal4.md: 0006-0009 against upstream's
rules; patches re-exported, block_source tests and host-smoke). Then E (finding 18 needs the
owner's answer above). The tablet run of d927972, 0c4b277 and of seccomp-probe-app.sh's changes
(4af013e, f3c2df3) only when the owner asks. Before goal 5: hosted CI and a scheduled canary
(G9), the tablet run on the new pin. G20 waits for the series' offer; G21 comes with goal 5.
