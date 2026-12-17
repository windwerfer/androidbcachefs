# HANDOFF

Current state only, at most 60 lines (AGENTS.md section 10). History is in
[docs/agents/devlog.md](docs/agents/devlog.md).

## State: goals 1, 2 (host half) and 3 met; the fix-3 brief (A1-A10, B1-B12) is done
- Sessions fix-3, fix-4 and fix-5 (2026-12-16 to 2026-12-17) did the review-1 brief. No device
  in any of them: `scripts/android-smoke.sh` not run since d04a178.
- Committed: A1 7d04222, A2 3aa2979 + badb658, A3 65a426d, A4 1786e72, A5 14a5dc3, A6 d675f36,
  A7 8e96995, A8 2f54424, A9 0b6259e, A10 0eed6b8, B1 31797cb, B2 d1e5d54, B3 dc82f48,
  B4 0e4e6e3, B5 4e07444, B6 f87105f, B7 3874c7b + 0237e35, B8 3cc9cb5, B9 a3cbdc2 + 3588cec,
  B10 1e51fe9 + 9037aaf + 27f571e, B11 9724955 + 8ec53aa, B12 71ead46; the two owner additions
  (G17 egui direction, Kotlin growth rule) e4a723e.
- Not done: B10's subvolume/snapshot image and older-tools image (G19: a snapshot needs a mount
  or an offline maker; `--version` cannot go with `--source`).
- Not run on the tablet: fix-1's R20, fix-2's streaming, A1's poisoning, A5's uninstall. The app
  `org.androidbcachefs.smoke` was left installed by the last device run (d04a178); the next run
  removes it.
- Canary (B6), 2026-12-16 at 4e07444: upstream HEAD 66f0d49, 546 commits after the pin; patch 0001
  conflicts in `Cargo.toml` (upstream rewrote its `[patch.crates-io]` table). gaps.md G9.
- The NDK is fetched by `scripts/android-ndk.sh` into `$ABFS/toolchain/ndk-r27c` (G3 closed); the
  old hand-made `$ABFS/ndk` is identical and unused, removable.
- Uncommitted: none.

## For the owner
- Contract change (B11, by the brief, review R22): block-source.md *Read-only* now requires that
  every engine open goes through one constructor (today `read_image` in `tools/smoke-walk`).
  Factual correction: code-quality.md *Gates* names the lint gate.
- Upstream bug found (B10, pitfalls): `bcachefs format` with a passphrase silently skips
  `--source` (exit 0, empty filesystem). Not reported (AGENTS.md section 7).
- Kotlin layer (AGENTS.md section 2): unchanged, 2 files, 92 lines; the APK carries kotlin-stdlib
  2.5.0 and org.jetbrains:annotations 13.0 (both Apache-2.0), no AndroidX. Inventory:
  [docs/licences.md](docs/licences.md); `scripts/ci.sh` prints this at its end.
- SPDX lines of our own files now say `GPL-2.0-only` (the same licence as `GPL-2.0`, the newer id).
- Contract changes of fix-3 (owner decisions of 2026-12-16): jni-boundary.md Errors (poisoning)
  and Threading (G18); contracts/README.md rules 1 and 2; test-images.md (images on the tablet).
- The canary result above: moving the pin means redoing 0001 against upstream's new patch table.
- G17 (kotlin-stdlib) and G15 (uniffi, JNA): decide before any publication.
- G2: whether and when the linux-keyutils fix is offered upstream (sessions do not file it).

## Gates (dev container, 2026-12-17)
- At e4a723e: `scripts/ci.sh` exit 0, 7 gates (docs-check, keyutils-check, android-check,
  android-build, host-check, lint, host-smoke), log `/var/tmp/abfs/logs/ci-fix5.log`, warm
  caches. host-smoke now reads 4 image kinds (smoke, compressed, encrypted, many).
- Negative checks run once: a changed sha256 in the Gradle verification metadata fails
  android-build (B8); android-build without env.sh stops naming android-ndk.sh (B9).

## Exact next step
No brief is open. The next unmet goal is goal 2's second half: the block-source trait (G10; the
hook is our own patch first, owner decision 2026-12-16), then goal 4's review. A device session
to rerun `scripts/android-smoke.sh` (untried: R20, streaming, poisoning, uninstall) only when the
owner says so.
