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

## Fixed in fix-1 (from review-1: R4, R20, R8)
- R4 (5f9caf9): the walk refuses a file over 256 MiB (`try_reserve`, no abort) and a directory
  met twice or nested past 256 levels. host-smoke.sh has two new hostile trees, a 1 PiB sparse
  file and a dirent cycle, each required to exit 1 with its error ([works](docs/works.md), G14).
- R20 (0182aec): the JNI library checks the reply send, waits at most 600 s for the engine thread,
  and the activity catches `Throwable` last. Built without a device; not run on the tablet.
- R8 (b67d92d): stale statements in gaps, works, pitfalls (device runs dated 2026-12-15 UTC),
  android-build (the platform-tools licence warning still prints), tree-manifest.py, ROADMAP.

## Gates (dev container, 2026-12-16)
- At b67d92d: `scripts/host-smoke.sh` exit 0 (log `host-smoke-fix1.log` under
  `/var/tmp/abfs/logs/`), `scripts/android-check.sh` exit 0, `scripts/keyutils-check.sh` exit 0,
  `scripts/docs-check.sh` exit 0. The `.so` and APK built as android-smoke.sh builds them.
- `scripts/android-smoke.sh` last ran at d04a178 (exit 0 twice, negative run exit 1); not rerun
  after R20 (no device in fix-1).

## Open questions for the owner
- G17: the APK bundles kotlin-stdlib (Apache-2.0) in a GPL-2.0 app. G15: uniffi and JNA licences.
- G2: whether and when the linux-keyutils fix is offered upstream (sessions do not file it).
- code-quality.md's *Gates* section still says the pins "come with the Android layer"; they are in
  docs/android-build.md now. A contract edit needs a decisions.md entry (contracts README rule 1).
- The JNI boundary contract has no rule that engine work stays on a thread that never exits
  (G18); proposing one is a contract change.

## Exact next step
The rest of review-1 (`~/abfs-manager/reviews/review-1.md`, outside the repo) waits for the owner.
Goal 3 is done. Next by the roadmap: the CI and upstream-canary work before goal 2 (G9; needs a
runner, the toolchain scripts and a cache of the downloads), or goal 4's code-quality review
against [docs/contracts/code-quality.md](docs/contracts/code-quality.md) (goals 2 and 3 have
passed). Which one first is the owner's call in the next brief.
