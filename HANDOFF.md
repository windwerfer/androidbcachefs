# HANDOFF

Current state only, at most 60 lines (AGENTS.md section 10). History is in
[docs/agents/devlog.md](docs/agents/devlog.md).

## For the manager (NEED_MANAGER)
- **block-source.md *Read-only* layer 5** says neither source holds a write handle. The usbfs fd
  is open for writing, as usbfs needs (recalled, not checked), so smoke-walk skips the fdinfo check
  for a USB source (8f3afe4). Layer 5 needs a USB sentence (a contract change, not made).
- **AGENTS.md section 3** has no row for `scripts/usb-smoke.sh` (a device gate like android-smoke);
  not added.

## For the owner
- **Pending S5 tablet re-run** (the 16 KiB usbfs fix, 07ac701): install the APK over USB
  (`adb install -r /var/tmp/abfs/build/android-smoke/gradle/app/outputs/apk/debug/app-debug.apk`),
  then over Wi-Fi (port 5555) `scripts/usb-smoke.sh --no-install` (background, log
  `/var/tmp/abfs/logs/usb-smoke.log`); then G24/G30 into a new `docs/probes/usb.md`, works.md.
- **Hardware for S5 and S9:** the E12 stick made as `docs/usb-stick.md` says; an OTG adapter that
  carries data; adb over Wi-Fi. If Android offers to set up or format the stick, decline (G30).
- **Linux constants still unverified** (choices 2026-12-19): usb-storage `max_sectors` 240,
  `SD_TIMEOUT` 30 s, `SD_MAX_RETRIES` 5, GET MAX LUN 10 s, reset 5 s.
- Still open from before: CI local only (G9); finding 45; `Aligned` upstream (D3); minSdk in
  `android-ndk.sh`; AGP's Kotlin Gradle plugin; the app crashes if the library does not load; B11;
  upstream `format --source` passphrase bug; G15; G2.

## State: session g5-s7-app-core (done)
- **Committed:** 47ca720 `tools/android-glue` (engine thread `run`, poison, logcat and stderr
  pump, JNI strings), the smoke library on it, G11's forced-panic test; a79e9d5
  `fs_read::read_super`; 0d463dd `tools/app/rust` (`abfs-app`): registry, ids, rows, E7 symlinks
  and MIME, error kinds, locked root, gone detection, image test in host-smoke; d9def3a the JNI
  calls (`UsbVolumes`, `MainActivity.status`, `Provider.*`, exceptions as E2); e9ef1fa
  jni-boundary.md as E2 decides (the smoke calls are in its *The calls*); a108856 android-build
  builds and checks `libabfs_app.so`. Choices 2026-12-20 (g5-s7).
- **Not yet:** the JNI layer never ran (no APK until S8); `scripts/licences.sh` still reports the
  smoke library's crates (same crates as the app's); documents-provider.md's E7 wording is S8's.
- **Uncommitted:** nothing (only `tools/target/`, not ours).
- **Ran (dev container, 2026-12-20):** tools tests 130 passed, 2 ignored
  (`tools-test-g5-s7.log`); `scripts/lint.sh` ok (first run failed: shellcheck SC2316 in
  android-build.sh, fixed in a108856); `scripts/android-build.sh` ok; `scripts/ci.sh` on a108856
  "passed: 7 gates" (`ci-g5-s7-app-core.log`, host-smoke's app lines in `logs/ci/host-smoke.log`);
  `scripts/docs-check.sh` ok. Nothing on the tablet.

## Exact next step
1. Next coding session: `g5-s8-provider` (plan-goal5 S8): `tools/app/` Gradle project with
   `MainActivity`, `UsbVolumes`, `Provider` and the proxy callback declaring the natives of
   `tools/app/rust/src/jni.rs`, manifest protection (4.1), the debug image root (E11; needs a JNI
   call to open an image file, a contract change to record), both APKs from android-build.sh,
   licences.sh on the app library, documents-provider.md *Checks* and E7 wording.
2. With the owner, any time (see "For the owner"): the S5 tablet re-run.
