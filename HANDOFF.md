# HANDOFF

Current state only, at most 60 lines (AGENTS.md section 10). History is in
[docs/agents/devlog.md](docs/agents/devlog.md).

## State: goals 1, 2, 3 met; G10 S1-S4 proved, S4 on the tablet; the app has no Kotlin
- Session tablet-proof (2026-12-19), docs only. `scripts/android-smoke.sh` exit 0 at ccaa4a1,
  2026-12-19 06:25:22Z, tablet `HA2A7MWP` (Lenovo TB336FU, Android 16, API 36, arm64-v8a), log
  `/var/tmp/abfs/logs/android-smoke-s4-nokotlin.log` (also `android-smoke.log`).
- The app: `app-debug.apk` 10 346 507 bytes (about 23 MB with Kotlin), 0 `.kt` files, one Java
  file (35 lines); `libabfs_android_smoke.so` exports
  `Java_org_androidbcachefs_smoke_SmokeActivity_runSmoke` and needs only
  `liblog.so libz.so libdl.so libc.so`.
- Result: all 14 entries read through `FileSource::from_fd` (D7) match
  `/var/tmp/abfs/images/smoke/smoke.manifest`; the image's sha256 on the tablet is unchanged
  (`695af1ba98d773fd14b36161ee9b835f8e6d4b24b7164f7fc9f04ad451b83157`); the app was uninstalled
  with its image and results. This proves S4 (the Android part of G10) and the Java + Rust app.
- Recorded in works.md (Android smoke test), gaps.md G10 (open for the USB source only),
  plan-g10.md status, ROADMAP goal 2 note, devlog.
- Earlier, unchanged: patches 0001-0009 (0009: an empty `REQ_PREFLUSH` write is a flush, D6),
  `bcachefs-tools/` and the pin `11c35f7`. `scripts/ci.sh` "passed: 7 gates" at a5d4fc3.
  Canary: 0001 conflicts at upstream 66f0d49 (G9). G19 images not made.

## For the owner
- **AGP needs the Kotlin Gradle plugin anyway:** AGP 9.5.3 asks for `kotlin-gradle-plugin`
  2.2.10 on the build classpath even with no Kotlin; a `classpath` constraint holds it at the
  cached 2.5.0 (build tool only, not in the APK; choices.md). Keep this, or accept a download.
- **Changed failure mode:** if the native library does not load, the app crashes (the crash
  buffer shows it in android-smoke.sh) instead of writing `result.error`.
- Gradle's own scripts are still Kotlin DSL (`*.gradle.kts`, not in the APK); Groovy if wanted.
- Still open: "flushes are counted" only partly met; the B11 contract change (one constructor,
  R22); upstream bug (`format` with a passphrase skips `--source`, not reported); G15 (uniffi,
  jni-sys licences) before any publication; G2 (keyutils fix upstream); moving the pin means
  redoing 0001.

## Exact next step
The next unmet goal in ROADMAP.md: goal 4, the code-quality review session against
[code-quality.md](docs/contracts/code-quality.md); findings recorded and fixed in small briefs.
Then the items before goal 5 (CI, canary on a moved pin, G9).
