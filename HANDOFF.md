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
- **Hardware for S5 and S9:** the E12 stick made as `docs/usb-stick.md` says; an OTG adapter that
  carries data; adb over Wi-Fi. If Android offers to set up or format the stick, decline (G30).
- **Linux constants still unverified** (choices 2026-12-19): usb-storage `max_sectors` 240,
  `SD_TIMEOUT` 30 s, `SD_MAX_RETRIES` 5, GET MAX LUN 10 s, reset 5 s.
- Still open from before: CI local only (G9); finding 45; `Aligned` upstream (D3); minSdk in
  `android-ndk.sh`; AGP's Kotlin Gradle plugin; the app crashes if the library does not load; B11;
  upstream `format --source` passphrase bug; G15; G2.

## State: session g5-s5b-usbfs-fix (done)
- **Committed:**
  - 07ac701 `Usbfs` bulk transfers in pieces of at most 16 KiB (usbfs's `MAX_USBFS_BUFFER_SIZE`;
    the first tablet run's `READ(10): data: ENOMEM`), one timeout for all pieces, a short piece
    ends the transfer; 5 tests
  - e878801 `usb-smoke.sh --no-install`: no build, no install, the owner's installed app kept, only its
    results removed (APK install over Wi-Fi adb drops on the tablet)
  - bee3db8 the two owner-approved contract edits (block-source *Checks*, test-images pointer)
  - c657acc choices (S5 items, 16 KiB pieces), G23/G24/G30, works, plan status, pitfalls
- **Uncommitted:** nothing (only `tools/target/`, not ours).
- **Ran (dev container, 2026-12-20):** tools tests 110 passed, 1 ignored
  (`tools-test-g5-s5b.log`); `scripts/android-build.sh` exit 0 (`android-build-g5-s5b.log`, APK
  20493067 bytes); `scripts/lint.sh` ok; `scripts/ci.sh` on c657acc "passed: 7 gates"
  (`ci-g5-s5b-usbfs-fix.log`); `scripts/docs-check.sh` ok. Nothing on the tablet.

## Exact next step
1. With the owner: install the new APK over USB
   (`adb install -r /var/tmp/abfs/build/android-smoke/gradle/app/outputs/apk/debug/app-debug.apk`),
   then over Wi-Fi (port 5555) run `scripts/usb-smoke.sh --no-install` (background, log
   `/var/tmp/abfs/logs/usb-smoke.log`).
2. Record G24 (ioctls, claim, read speed, errno and time on unplug) and G30 (what Android does on
   plug-in) in a new `docs/probes/usb.md`; update works.md and G23/G24/G30 from that run.
