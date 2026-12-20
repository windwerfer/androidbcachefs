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

## State: session g5-s6-fs-read (done)
- **Committed:** e762686 `tools/fs-read` (plan-goal5 S6, G25 closed): `open_engine`,
  `open_engine_path`, `init` and `read.rs` moved from smoke-walk; `Volume` with label, UUID, `stat`
  (kind, mode, size, mtime by `Fs::time_to_timespec`), `read_dir`, `read_at` (any offset and
  length), `read_link`, `sectors_written`, `close`; `fs_read::Error` keeps the engine's
  `BchError`. smoke-walk's walk rebuilt on it, manifests unchanged. Image tests
  (`tools/fs-read/tests/image.rs`, on `main`, only with `--ignored`) through `FileSource` and
  `UsbSim` at 512 and 4096 against the source tree; host-smoke.sh runs them. Choices recorded.
- **Uncommitted:** nothing (only `tools/target/`, not ours).
- **Ran (dev container, 2026-12-20):** tools tests 116 passed, 1 ignored
  (`tools-test-g5-s6.log`); fs-read image tests ok on file, usb-512, usb-4096; `scripts/lint.sh`
  ok; `scripts/host-smoke.sh` passed (`host-smoke-g5-s6.log`, 17 Rust manifests equal to the
  Python ones); `scripts/ci.sh` on e762686 "passed: 7 gates" (`ci-g5-s6-fs-read.log`);
  `scripts/docs-check.sh` ok. Nothing on the tablet.

## Exact next step
1. Next coding session: `g5-s7-app-core` (plan-goal5 S7): `tools/android-glue` out of the smoke
   library, `tools/app/rust` (`abfs-app`) on `fs_read::Volume`, jni-boundary.md as E2 decided.
2. With the owner, any time (see "For the owner"): the S5 tablet re-run below.
