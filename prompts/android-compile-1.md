# Brief: repo skeleton and first Android compile of the bcachefs engine

## Goal
Set up the androidbcachefs repository (layout modelled on /workspaces/winbcachefs, read-only reference) and get the upstream bcachefs-tools engine crate (`bcachefs-kernel`: `fs/` + `os/linux_user`) to pass `cargo check --target aarch64-linux-android` with a minimal patch series. Compile only. No runtime work, no app, no I/O redesign.

Background: a probe of plain upstream bcachefs-tools at 11c35f7 with NDK r27c (API 29) found:
- C deps are only needed for bindgen headers in `os/linux_user/shim/build.rs:46` (liburcu, zlib, lz4, zstd via pkg-config). liburcu 0.15.3 cross-builds cleanly with the NDK; header-only .pc files were enough for lz4/zstd/zlib.
- The single hard error: `linux-keyutils` 0.2.5 `src/errors.rs:83` calls `libc::__errno_location()`; on Android it is `libc::__errno()`. It blocks the whole engine.
- With `--no-default-features`: `fs/util/plymouth.rs:16,23` uses `std::os::linux::net::SocketAddrExt` (absent on Android); `os/linux_user/blkdev.rs:323` `rustix::io::ReadWriteFlags` (maybe fallout).
- The real error count is unknown until the keyutils error is fixed.

## Items
1. Skeleton: `README.md` (short, honest: experimental feasibility work, nothing works on a phone yet), `CLAUDE.md`/`AGENTS.md` with the rules below, `.gitignore` (ignore `bcachefs-tools/`), `UPSTREAM` (bcachefs-tools URL + commit 11c35f7), `LICENSE` (GPL-2.0, like upstream), `HANDOFF.md`, `docs/agents/devlog.md`.
2. `scripts/apply-patches.sh`: rebuild a gitignored `bcachefs-tools/` clone from `UPSTREAM` + `patches/` (same idea as winbcachefs).
3. `scripts/android-deps.sh`: cross-build liburcu into `/var/tmp/abfs/sysroot` and provide the pkg-config setup (.pc files, PKG_CONFIG_* for cross) that the shim's build.rs needs. Idempotent.
4. Fix the `linux-keyutils` errno issue in the most upstreamable minimal way (e.g. a fixed copy of the crate under `patches/` or `third_party/` used via `[patch.crates-io]`, or a cfg making keyutils optional on Android; pick one and record why in docs/agents/devlog.md).
5. Then fix the bionic/Android compile errors in the engine with minimal, cfg-gated patches. Do not change behaviour on Linux.
6. `scripts/android-check.sh`: sources `/var/tmp/abfs/env.sh`, runs deps + apply-patches + `cargo check --target aarch64-linux-android -p bcachefs-kernel`. This is the gate.
7. `docs/findings.md`: what compiles; remaining runtime blockers for an unprivileged app (blkdev opening `/dev` with O_DIRECT and BLK* ioctls, keyctl in keyring.rs, io_uring (upstream falls back to sync I/O), sysfs/debugfs in fs.rs/kobject.rs); the `bcachefs` CLI blockers (`rsblkid-sys` needs libblkid, `fuser` build script) as out of scope.

## Gates (run all, report results in HANDOFF)
- `scripts/android-check.sh` exits 0. If not reachable this session: HANDOFF lists the remaining errors grouped with file:line.
- Host check still passes on the patched tree: `cargo check -p bcachefs-kernel` (x86_64 Linux).
- `git status` clean at the end except gitignored files.

## Rules
- Environment: `source /var/tmp/abfs/env.sh` (NDK r27c, API 29, CARGO_TARGET_DIR=/var/tmp/abfs/target). Big downloads and build output go under /var/tmp/abfs, never the repo.
- Good code, no shortcuts, minimal diff to upstream, cfg-gated for Android. No comments unless truly necessary; notes go to docs/agents/devlog.md. No unrealistic promises in README.
- Small, path-limited commits as you go. Author and committer are the repo-local config (Thomas Barth). Every commit message ends, after a blank line, with exactly:
  Assisted-by: Claude Opus 5.5 via Claude Code (implementation)
  Assisted-by: Grok (project management and review)
- Never push. Never force-push. Never move tags.
- Never touch block devices, SD cards or USB disks. Never edit `scripts/run-gated.sh`. Never modify /workspaces/winbcachefs.
- Stop and write HANDOFF.md (done, open, flakes, next step) plus a devlog entry in one commit if blocked or when the quota ends.
