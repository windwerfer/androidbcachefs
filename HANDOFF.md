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

## Done in fix-2: files are read as a stream (2f5992e)
- `tools/smoke-walk` has no whole-file buffer and no file-size limit (`MAX_FILE_BYTES` is gone).
  `Entry::File` carries a `FileData` the visitor pulls from (`size()`, `next_chunk()`): pieces of
  at most 1 MiB (`io::MAX_IO_SIZE`) in the walk's one buffer. Symlink targets are read whole, at
  most 4096 bytes (`MAX_SYMLINK_BYTES`, named error).
- host-smoke copies and the JNI library hashes piece by piece. Peak RSS of host-smoke: 19 744 KiB
  reading 1.3 GB of files, 19 732 KiB for one 6-byte file ([works](docs/works.md)).
- The 1 PiB hostile file is refused by the harness's byte budget (`abfs-host-smoke --max-bytes`,
  default 64 GiB), not by the read path. Cycle and depth guards unchanged.
- From fix-1 (review-1 R4, R20, R8): R20's JNI changes are built but not run on the tablet.

## Gates (dev container, 2026-12-16)
- At 2f5992e, tree clean: `scripts/host-smoke.sh` exit 0 with all hostile cases (log
  `host-smoke-fix2.log` under `/var/tmp/abfs/logs/`), `scripts/android-check.sh` exit 0,
  `scripts/keyutils-check.sh` exit 0, the `.so` and APK built as android-smoke.sh builds them
  (log `android-build-fix2.log`). `scripts/docs-check.sh` exit 0 at the docs commit.
- `scripts/android-smoke.sh` last ran at d04a178 (exit 0 twice, negative run exit 1); not rerun
  after fix-1 or fix-2 (no device in either).

## Open questions for the owner
- G17: the APK bundles kotlin-stdlib (Apache-2.0) in a GPL-2.0 app. G15: uniffi and JNA licences.
- G2: whether and when the linux-keyutils fix is offered upstream (sessions do not file it).
- code-quality.md's *Gates* section still says the pins "come with the Android layer"; they are in
  docs/android-build.md now. A contract edit needs a decisions.md entry (contracts README rule 1).
- The JNI boundary contract has no rule that engine work stays on a thread that never exits
  (G18); proposing one is a contract change.

## Exact next step
The remaining review items wait for the owner. A rerun of `scripts/android-smoke.sh` on the
tablet would cover fix-1's R20 and fix-2's streaming in the app, when a brief allows the device.
Goal 3 is done. Next by the roadmap: the CI and upstream-canary work before goal 2 (G9; needs a
runner, the toolchain scripts and a cache of the downloads), or goal 4's code-quality review
against [docs/contracts/code-quality.md](docs/contracts/code-quality.md) (goals 2 and 3 have
passed). Which one first is the owner's call in the next brief.
