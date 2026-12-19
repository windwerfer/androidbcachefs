# HANDOFF

Current state only, at most 60 lines (AGENTS.md section 10). History is in
[docs/agents/devlog.md](docs/agents/devlog.md).

## For the owner
- **`Aligned` in the upstream series:** about 240 lines of 0006 with no caller in the engine
  (D3). Keep it, or move it to `tools/block-source` before the series is offered upstream.
- Still open from before: minSdk set in `android-ndk.sh` (finding 25, choices.md); the new
  engine dependencies with the pin (licences.md); AGP's Kotlin Gradle plugin held at 2.5.0; the
  app crashes if the library does not load; Gradle scripts in Kotlin DSL; "flushes are counted"
  partly met; the B11 contract change; upstream bug (`format` with a passphrase skips
  `--source`); G15 before any publication; G2.

## Owner decisions of 2026-12-19 (recorded in docs/agents/decisions.md)
- **Finding 44:** block-source.md's error table has the sixth kind `Geometry` (`EINVAL`). Done
  in bf0fdfc.
- **Finding 41:** code-quality rule 7 says sourced files carry `# shellcheck shell=bash`, an SPDX
  line and what they set, no shebang or `set`. Done in bf0fdfc; the three sourced scripts comply
  (`lib.sh` and `android-env.sh` headers now name what they set).
- **Finding 18:** engine stderr to logcat inside the JNI library, with `libc` or `rustix` as a
  direct dependency, is approved. Not implemented: session E.

## State: session goal4-fix-j2 (finishes goal4-fix-j)
- **Committed:** 3a3467b (patches 0006, 0007, 0009: findings 43, 44, 46), 4fc8739
  (seccomp-probe manifest SPDX), bf0fdfc (contracts, decisions, sourced-script headers), and
  this file with review-goal4 (41, 43, 44, 46 marked fixed; open: 18, 45) and the devlog.
- **Uncommitted:** nothing (`git status` clean apart from `tools/target/`). bcachefs-tools/ and
  patches/ untouched this session.
- **Ran (dev container, 2026-12-19):** `scripts/lint.sh` ok; `scripts/docs-check.sh` ok;
  `scripts/ci.sh` running on this commit (log `/var/tmp/abfs/logs/ci-goal4-fix-j2.log`).

## Exact next step
1. Session E, review-goal4 finding 18 (android-logging): pump the engine's stderr to logcat
   inside `tools/android-smoke/rust/`, with `libc` or `rustix` as a direct dependency (owner
   decision 2026-12-19); record the gap first; licences.md for the dependency. No tablet run
   unless the owner asks.
2. Then Goal 4 is complete (finding 45 waits for the upstream offer, session K). The tablet runs
   (d927972, 0c4b277, seccomp-probe changes) only when the owner asks.
