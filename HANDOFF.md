# HANDOFF

Current state only, at most 60 lines (AGENTS.md section 10). History is in
[docs/agents/devlog.md](docs/agents/devlog.md).

## State: goals 1, 2 (host half) and 3 met
- Goal 3, 2026-12-15: `scripts/android-smoke.sh` exited 0 twice in a row at d04a178 on the Lenovo
  TB336FU (HA2A7MWP), Android 16 (API 36), arm64-v8a. The engine read the 14-entry image in a
  normal app with the same manifest as on the host, no crash, image unchanged. The negative run
  (`--expect` with one hash changed) exited 1. Details: [works](docs/works.md).
- G1 closed: patches 0004 and 0005 hold in the app (no SIGSYS). 0005's keyring path is not
  reached by the unencrypted test image.
- The app `org.androidbcachefs.smoke` is left installed on the tablet, with the 64 MiB test image
  in its own files directory (`adb uninstall org.androidbcachefs.smoke` removes both).

## Fixed this session, from the device runs
- `adb exec-in` ended before the remote `mv`: the image is now sent with `adb shell -T`
  (2f457c2, [pitfalls](docs/pitfalls.md)).
- G18: the app crashed (SIGSEGV in liburcu's `wait_for_readers`) after the right result: the
  engine's set-up registers its thread with RCU for good and ran on a Kotlin thread that ended.
  The native library now runs the engine on one thread of its own that never exits; the script
  fails if the app is gone 10 s after its result (d04a178).

## Gates at the end of this session (dev container)
- `scripts/android-smoke.sh`: exit 0, twice, at d04a178 (logs `android-smoke-run{3,4}.log` under
  `/var/tmp/abfs/logs/`); negative run exit 1 (`android-smoke-negative.log`).
- `scripts/host-smoke.sh`: exit 0 at 8fdb3f3. `scripts/docs-check.sh`: exit 0 at the last commit.
- `scripts/android-check.sh` not rerun: no engine or patch change since 561fa29.
- The Gradle build prints `License for package Android SDK Platform-Tools not accepted`; the
  build still passes. Not investigated.

## Open questions for the owner
- G17: the APK bundles kotlin-stdlib (Apache-2.0) in a GPL-2.0 app. G15: uniffi and JNA licences.
- G2: whether and when the linux-keyutils fix is offered upstream (sessions do not file it).
- code-quality.md's *Gates* section still says the pins "come with the Android layer"; they are in
  docs/android-build.md now. A contract edit needs a decisions.md entry (contracts README rule 1).
- The JNI boundary contract has no rule that engine work stays on a thread that never exits
  (G18); proposing one is a contract change.

## Exact next step
Goal 3 is done. Next by the roadmap: the CI and upstream-canary work before goal 2 (G9; needs a
runner, the toolchain scripts and a cache of the downloads), or goal 4's code-quality review
against [docs/contracts/code-quality.md](docs/contracts/code-quality.md) (goals 2 and 3 have
passed). Which one first is the owner's call in the next brief.
