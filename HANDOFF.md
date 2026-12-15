# HANDOFF

Current state only, at most 60 lines (AGENTS.md section 10). History is in
[docs/agents/devlog.md](docs/agents/devlog.md).

## In progress: smoke-android-1 (2026-12-15), goal 3
- Done: G1 patches 0004 (no `IoUring::new` on Android) and 0005 (`request_key` without the
  keyring on Android); `scripts/android-check.sh` exit 0 and host `cargo check` exit 0 with them.
- Done: linux-keyutils 0.2.5 -> 0.2.6 (third_party, PROVENANCE, keyutils-check, patch 0001).
- Done: `tools/smoke-walk` (the walk, shared; host-smoke output unchanged, host-smoke.sh exit 0),
  the JNI library, the app (`org.androidbcachefs.smoke`) and `scripts/android-smoke.sh`; the APK
  builds (pins: docs/android-build.md).
- **Blocked: the tablet left adb** (listed at 22:2x, gone from 22:49 on 2026-12-15; `adb devices`
  is empty). Owner: plug the tablet back in, unlock it, accept the USB-debugging prompt if shown.
- Next: `scripts/android-smoke.sh` twice, the negative run, then works/ROADMAP/gaps/devlog.

## Last session: smoke-host-1 (2026-12-15), finished

Roadmap goal 2, host half: the engine reads a bcachefs image file read-only on the host.
- `scripts/make-test-image.sh`: a fixed tree (14 entries: 1 MiB and 5 MiB data, empty file, nested
  directories, non-ASCII name, symlink, lost+found) put into a 64 MiB image file by
  `bcachefs format --source`, no root or mount; manifest by `scripts/tree-manifest.py`.
- `tools/host-smoke`: opens it with the engine (`read_only` + `nochanges`, `O_RDONLY`, checked in
  `/proc/self/fdinfo`), walks it by readdir and lookup, reads data through upstream's
  `src/wrappers/io.rs` (`#[path]`), copies the tree out.
- `scripts/host-smoke.sh` (gate in AGENTS.md): compares with the manifest, checks the image's
  sha256, runs three hostile copies. Results: [docs/works.md](docs/works.md#host-smoke-test).

Gates, 2026-12-15 in the dev container, at 1cde836:
- `scripts/host-smoke.sh`: exit 0 twice from an empty `/var/tmp/abfs/images/`; with a wrong hash in
  a copy of the manifest (`--expect`): exit 1, the line in the log's diff.
- `scripts/docs-check.sh`: exit 0. `cargo check --locked -p bcachefs-kernel` (host): exit 0.
- `scripts/android-check.sh`: not run; no patch and no Rust used for Android changed.

Choices made (no owner decision needed):
- No patch in `patches/`: the engine already opens an image by path read-only (G10 option a).
- `test-images.md` rule 3 now names `bcachefs format --source`, as the brief asked. Its revision row
  has no decisions.md entry, which contracts README rule 1 asks for: the owner may want to add one.

## Open questions for the owner
- G2: whether and when the linux-keyutils fix is offered upstream (sessions do not file it).
- The decisions.md entry for the test-images change above (optional, see contracts README rule 1).

## State of the project
- Engine (upstream 11c35f7 + 3 patches): type-checks for Android; reads an image file on the host.
- Goal 2: image read met; the block-source trait half open (G10: hook points recorded, not designed).
- Nothing has run on a phone yet. G1 fix (no io_uring, no keyring on Android) is goal 3's.
- New gaps: G13 (no ptrace in the container: syscalls not traced), G14 (few hostile cases).

## Exact next step
Goal 3, the Android smoke test on the tablet, from an image file: the G1 patches (`blkdev.rs` without
`IoUring::new`, reached at start-up by `linux_shrinkers_init()`; `request_key` without `keyctl`), a
minimal app that runs the `tools/host-smoke` walk on an image pushed with adb, and the same manifest
comparison. Needs from the owner, warned first: the tablet plugged in and the adb server running on the
owner's host (`ADB_SERVER_SOCKET=tcp:host.containers.internal:5037`). Not part of this step: the trait
(G10), CI (G9).
