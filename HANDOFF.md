# HANDOFF

Current state only, at most 60 lines (AGENTS.md section 10). History is in
[docs/agents/devlog.md](docs/agents/devlog.md).

## For the manager (NEED_MANAGER)
- **block-source.md *Read-only* layer 5** says neither source holds a write handle. The usbfs fd
  is open for writing, as usbfs needs (recalled, not checked), so smoke-walk skips the fdinfo check
  for a USB source (8f3afe4). Layer 5 needs a USB sentence (a contract change, not made).
- **jni-boundary.md** (S7, E2): the smoke app now has two more hand-written calls, `runUsbSmoke`
  and `usbNotOpened` (b88fdcd). "Adding a kind of call is a change to this contract": record them
  when S7 rewrites the contract.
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

## State: session g5-s7-app-core (in progress)
- **Committed:** 47ca720 `tools/android-glue` (engine thread, poison, logcat, JNI strings), the
  smoke library on it; G11's forced-panic test (`tools/android-glue/tests/poison.rs`).
- **Next in this session:** `tools/app/rust` (`abfs-app`): registry, ids, rows, filters, MIME,
  errors and exceptions, JNI exports; then jni-boundary.md (E2), docs, gates.

## Exact next step
1. Next coding session: `g5-s7-app-core` (plan-goal5 S7): `tools/android-glue` out of the smoke
   library, `tools/app/rust` (`abfs-app`) on `fs_read::Volume`, jni-boundary.md as E2 decided.
2. With the owner, any time (see "For the owner"): the S5 tablet re-run below.
