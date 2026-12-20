# HANDOFF

Current state only, at most 60 lines (AGENTS.md section 10). History is in
[docs/agents/devlog.md](docs/agents/devlog.md).

## For the manager (NEED_MANAGER)
- **block-source.md *Read-only* layer 5** says neither source holds a write handle. The usbfs fd
  is open for writing, as usbfs needs (recalled, not checked), so smoke-walk skips the fdinfo check
  for a USB source (8f3afe4). Layer 5 needs a USB sentence (a contract change, not made).
- **AGENTS.md section 3** has no row for `scripts/usb-smoke.sh` (a device gate like android-smoke);
  not added. Its sentence "There are no Java gates yet (Android lint, formatter: gap G16)" and
  code-quality.md *Gates* ("no Android lint") are stale since ced1606: android-build.sh runs
  Android lint on `tools/app` (factual corrections, not made: outside this brief's files).

## For the owner
- **Pending S5 tablet re-run** (the 16 KiB usbfs fix, 07ac701): install the APK over USB
  (`adb install -r /var/tmp/abfs/build/android-smoke/gradle/app/outputs/apk/debug/app-debug.apk`),
  then over Wi-Fi (port 5555) `scripts/usb-smoke.sh --no-install` (background, log
  `/var/tmp/abfs/logs/usb-smoke.log`); then G24/G30 into a new `docs/probes/usb.md`, works.md.
- **Java growth (E8), as reported by `scripts/licences.sh`:** `tools/app/src/main` 4 files, 434
  lines; `tools/app/src/debug` 1 file, 35 lines (debug APK only); the smoke app 150 lines; no Java
  library in any APK.
- **Hardware for S5 and S9:** the E12 stick made as `docs/usb-stick.md` says; an OTG adapter that
  carries data; adb over Wi-Fi. If Android offers to set up or format the stick, decline (G30).
- **Linux constants still unverified** (choices 2026-12-19): usb-storage `max_sectors` 240,
  `SD_TIMEOUT` 30 s, `SD_MAX_RETRIES` 5, GET MAX LUN 10 s, reset 5 s.
- Still open from before: CI local only (G9); finding 45; `Aligned` upstream (D3); minSdk in
  `android-ndk.sh`; AGP's Kotlin Gradle plugin; the app crashes if the library does not load; B11;
  upstream `format --source` passphrase bug; G15; G2.

## State: session g5-s8-provider (done)
- **Committed:** fbcc391 owner decision 2026-12-20 (debug-only JNI call) in decisions.md,
  `api::open_image`, `DebugImageActivity.openImage` behind the feature `debug-image`, jni-boundary
  *Debug-only*; ced1606 `tools/app` (Java glue, manifest protection, debug image root, both APKs,
  Android lint offline in android-build.sh; G16, G21, G26); ec988dd licences.sh on the app;
  08cab99 documents-provider.md (E7, *Checks*). Choices 2026-12-20 (g5-s8).
- **Not yet:** nothing of the app has run on the tablet (no brief for it): untested there are the
  JNI layer, `content query` on the image root (whether the shell may query a provider guarded by
  `MANAGE_DOCUMENTS`), the shell starting the DUMP-guarded activity, and the detach receiver.
- **Uncommitted:** nothing (only `tools/target/`, not ours; the briefed `cargo test` in `tools/`
  without `CARGO_TARGET_DIR` builds into it).
- **Ran (dev container, 2026-12-20):** tools tests 132 passed, 2 ignored
  (`tools-test-g5-s8.log`); `scripts/lint.sh` ok; `scripts/android-build.sh` ok (lint "No issues
  found" after three fixes: receiver flag, ChromeOS ABI check off, backup rules);
  `scripts/licences.sh` ok; `scripts/ci.sh` on 08cab99 "passed: 7 gates"
  (`ci-g5-s8-provider.log`); `scripts/docs-check.sh` ok. Nothing on the tablet.

## Exact next step
1. Next coding session: `g5-s9-e2e` (plan-goal5 S9): `scripts/usb-provider-smoke.sh` with the
   owner's stick (owner present): root listed, all documents walked through the provider, each
   file read with `content read` and hashed against the manifest, mode `"w"` refused, the root
   gone after unplug; ROADMAP goal 5, works.md. Its first step can be the debug image root on the
   tablet (docs/android-build.md *The app*), if its brief allows the tablet.
2. With the owner, any time (see "For the owner"): the S5 tablet re-run.
