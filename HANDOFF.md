# HANDOFF

Current state only, at most 60 lines (AGENTS.md section 10). History is in
[docs/agents/devlog.md](docs/agents/devlog.md).

## State: goals 1, 2, 3 met; the pin is upstream 66f0d49 (G9 pin move)
- Session g9-pin-move (2026-12-19): the pin moved from 11c35f7 (2026-12-04) to 66f0d49
  (2026-12-15, v1.40.2, upstream HEAD on 2026-12-19, 546 commits later). Commits 48c72c3 (pin,
  patches, tools/) and 649362d (smoke-walk clippy fix).
- Series: 0001 redone on upstream's new `[patch.crates-io]` table (adds linux-keyutils only);
  0008 rebased (`Opts` is `OptsGiven` upstream); 0002-0007, 0009 apply unchanged; none dropped.
  `scripts/apply-patches.sh` applies all 9 from scratch on a copy (exit 0).
- tools/: num-traits entry removed (upstream dropped its fork); funty entry added as upstream's;
  Cargo.lock at upstream's versions (`scripts/tools-sync.sh` ok, 109 packages). smoke-walk follows
  upstream's API (`OptsGiven`, `DType`, `subvol: u32`). Rust stays 1.100.0 (no toolchain file).
- Tests: `cargo test --locked -p bcachefs-kernel block_source` 17 passed; tools/ 19 passed.
- ci.sh: first run at 48c72c3 failed at lint (clippy `useless_conversion`, exit 101; fixed in
  649362d). Second run at 649362d: exit 0, "passed: 7 gates" (host-smoke 639 s, every image kind
  matched), log `/var/tmp/abfs/logs/ci-g9-pin-move.log` (the first run's log was overwritten).
- Recorded in works.md (engine, tools-sync, host smoke), gaps.md G9 and G4, licences.md, devlog.
- Earlier, unchanged: S4 and the Kotlin-free app proved on the tablet at ccaa4a1 (works.md).

## For the owner
- **New engine dependencies with the pin** (upstream's, not ours): bitvec, funty (upstream's git
  forks), radium, tap, wyz (`MIT`), sum-refinements, pin-init from git (`MIT OR Apache-2.0`);
  68 crates in the .so (was 63); all permissive ([licences](docs/licences.md)). Accept, or say.
- **AGP needs the Kotlin Gradle plugin anyway:** AGP 9.5.3 asks for `kotlin-gradle-plugin`
  2.2.10 on the build classpath even with no Kotlin; a `classpath` constraint holds it at the
  cached 2.5.0 (build tool only, not in the APK; choices.md). Keep this, or accept a download.
- **Changed failure mode:** if the native library does not load, the app crashes (the crash
  buffer shows it in android-smoke.sh) instead of writing `result.error`.
- Gradle's own scripts are still Kotlin DSL (`*.gradle.kts`, not in the APK); Groovy if wanted.
- Still open: "flushes are counted" only partly met; the B11 contract change (one constructor,
  R22); upstream bug (`format` with a passphrase skips `--source`, not reported); G15 (uniffi,
  jni-sys licences) before any publication; G2 (keyutils fix upstream).
- The tablet has not run the moved pin (`scripts/android-smoke.sh` not run, by the brief).

## Exact next step
Goal 4: the code-quality review session against
[code-quality.md](docs/contracts/code-quality.md); findings recorded and fixed in small briefs.
Then before goal 5: hosted CI and a scheduled canary (G9), the tablet run on the new pin.
