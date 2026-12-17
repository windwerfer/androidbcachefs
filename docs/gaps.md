# Gaps

Every known shortfall, numbered G1, G2, ... Numbers are never reused. Status is one of: *open*,
*unverified* (read in the code, not tested), *answered* (the question is settled, the fix may still
be open), *fix planned* (with the roadmap goal that carries it), *closed* (with the commit).
Items marked *needs owner* wait for a decision only the owner can make.

## G1: Android's seccomp kills on io_uring and keyring syscalls
- **Status:** closed 2026-12-15 by patches 0004 and 0005 (commit 05c9753), proved by
  `scripts/android-smoke.sh` passing twice on the tablet at d04a178 ([works](works.md)): no SIGSYS.
  The keyring path of 0005 is not reached on the tablet: the app reads the unencrypted image. On
  the host (2026-12-17) the encrypted test image is read with the key passed to the engine's
  open, and without a key it reaches `request_key` and fails cleanly ([works](works.md)).
- **Question was:** does the app's seccomp filter return an error, so the engine's fallbacks run,
  or kill the process?
- **Answer:** it kills (SIGSYS) on `io_uring_setup`, `io_uring_enter`, `io_uring_register`,
  `keyctl`, `add_key`, `request_key`. Everything else tested works. Probe and limits (one device,
  Android 16 only, API 29 to 35 untested): [probes/seccomp.md](probes/seccomp.md).
- **Fix:** on Android, `os/linux_user/blkdev.rs` takes synchronous IO without trying
  `IoUring::new`; `request_key` in `os/linux_user/keyring.rs` returns ENOKEY without `keyctl`
  (`revoke_key` in `fs/data/checksum.rs` touches the keyring too); the app passes keys directly.
  No SIGSYS handler (decision 2026-12-15). Proven in the Android smoke test, not separately.
- **Seen in the host smoke test** (2026-12-15, read in the code, not traced, see G13):
  `IoUring::new` is reached at start-up, before any filesystem is opened:
  `os::shrinker::linux_shrinkers_init()` calls `blkdev::init()`. The harness and the CLI both call
  it first, so on Android the app would die there. In the dev container `io_uring_setup` returns
  ENOSYS (the container has its own seccomp filter) and the engine runs synchronous IO, the path
  goal 3 will take. `request_key` is reached only from `fs/data/checksum.rs` when the superblock key
  is passphrase-encrypted and no key was passed; the test image is unencrypted (no crypt field;
  crc32c checksums, no compression, block size 512, version 1.40), so it is not reached there.
- **The patches** (2026-12-15): 0004, `blkdev::init()` returns before `IoUring::new` on Android, so
  IO is synchronous and no ring or completion thread exists; 0005, `keyring::request_key` returns
  ENOKEY on Android without a syscall. `revoke_key` keeps its keyring use: only the CLI's
  `bcachefs set-passphrase` calls it. Non-Android code is unchanged. The proof is
  `scripts/android-smoke.sh` passing on the tablet (2026-12-15, see Status).

## G2: linux-keyutils upstream fix for bionic's errno
- **Status:** open, needs owner.
- `third_party/linux-keyutils` is 0.2.6 (since 2026-12-15; was 0.2.5) with one change in
  `src/errors.rs` (`__errno` on Android, see [pitfalls](pitfalls.md)). Drop `third_party/` and
  patch 0001 once a release has the fix.
- Needs: the owner decides whether and when the fix is offered upstream. Sessions do not file it.

## G3: the NDK setup lives only in /var/tmp/abfs/env.sh
- **Status:** closed 2026-12-17 by `scripts/android-ndk.sh` ([android-build](android-build.md),
  [works](works.md#engine)).

## G4: which rust-toolchain.toml wins inside bcachefs-tools/
- **Status:** answered 2026-12-16: the logs show it.
- Checked 2026-12-15: upstream at 11c35f7 has no toolchain file, so the root `rust-toolchain.toml`
  (1.100.0) applies. A pin bump can add one that wins. Since fix-3 (B1), `scripts/android-check.sh`
  and `scripts/host-smoke.sh` print `rustc -V`, `cargo -V` (as resolved in `bcachefs-tools/`, and
  for host-smoke also in `tools/`) and the NDK release at the start, so a log shows what was used
  (`android-check: rustc 1.100.0 (0ef1bc386 2026-11-09), cargo 1.100.0 (3acc79c0c 2026-11-05), NDK
  r27c (27.2.12479018)`, 2026-12-16). Policy for moving the pin: [android-build](android-build.md).

## G5: android-deps.sh rebuilds only on a version change
- **Status:** open.
- A library is skipped when the installed one has the pinned version, so a changed build recipe
  (flags, PIC) is not picked up. Needs a recipe stamp in the sysroot.

## G6: uses of /sys, /proc and /dev in the engine
- **Status:** unverified.
- `kobject.rs` and `debugfs.rs` in `os/linux_user` keep in-process trees, not `/sys`. Other uses
  in `fs/` and `os/linux_user` were not searched. An app may not be able to read them.

## G7: O_DIRECT and the BLK ioctls on Android
- **Status:** unverified.
- `open_flags()` in `os/linux_user/blkdev.rs` uses O_DIRECT unless `BLK_OPEN_BUFFERED`. Sizes come
  from `st_size` for a file and `BLKGETSIZE64` for a device; `BLKSSZGET` and `BLKROTATIONAL` are
  used too. The probe shows O_DIRECT works in an app on `/data` (f2fs); a file elsewhere and the
  ioctls are untested. The USB backend will not be a block device at all ([block-source](contracts/block-source.md)).

## G8: withdrawn
Withdrawn: it concerned tooling outside this repository.

## G9: CI and an upstream canary
- **Status:** open, *fix planned* before goal 5 (owner decision 2026-12-16, "roadmap order": goals
  2 and 3 stand by waiver). A local runner exists: `scripts/ci.sh` (every gate that needs no
  device); a hosted CI waits until the repository is pushed (owner, 2026-12-16).
- The canary exists and runs locally: `scripts/upstream-canary.sh` (scratch copy under
  `$ABFS/canary`, exit 1 is a warning about upstream); the pin move is in
  [android-build](android-build.md#moving-the-upstream-pin). Hosted CI and a scheduled canary are
  still missing.
- **Canary, 2026-12-16 at 4e07444:** upstream HEAD 66f0d49 (2026-12-15, 546 commits after the
  pin): patch 0001 (linux-keyutils `[patch.crates-io]`) conflicts in `Cargo.toml`, because upstream
  rewrote its patch table (new funty, fuser, walkdir entries; num-traits gone). 0002-0005 and the
  build were not tried. Moving the pin means redoing 0001 on the new table and checking whether
  `tools/Cargo.toml` still needs the num-traits entry ([works](works.md#upstream-canary)).

## G10: how the engine reads from a block source
- **Status:** open (partly answered 2026-12-15); the trait half of roadmap goal 2 waits on it.
- **Measured** (`scripts/host-smoke.sh`, [works](works.md)): the engine opens an image file by
  path itself and reads it correctly. `OpenFs::open` reaches `open_by_path` in
  `os/linux_user/blkdev.rs` from `read_super_and_backups` in `fs/sb/io.rs`, which asks for
  `BLK_OPEN_WRITE` unless `nochanges` is set (`read_only` alone still opens `O_RDWR`, and falls
  back to read-only only on EACCES). With `read_only` + `nochanges` the image is opened `O_RDONLY`
  (fdinfo flags `0o100000`), without `O_DIRECT` (the engine picks `nodirect_io` for it), and the
  journal is replayed in memory only. No patch was needed. So read-only depends on the one
  constructor that sets both options (`read_image` in `tools/smoke-walk`; review R22): the
  [block-source](contracts/block-source.md#read-only) contract keeps it to one.
- **Not proved:** nothing of the [block-source](contracts/block-source.md) trait is in that path.
  The engine's IO is `preadv` on the `BlockDevice`'s own fd (`submit_sync`, or the io_uring), its
  size `fstat`/`BLKGETSIZE64`, its block size `BLKSSZGET`.
- **Where a hook would go** (not designed, not built): `BlockDevice` holds an `OwnedFd`; a source
  object in its place would be used by `open_by_path`, `capacity`, `logical_block_size` and the
  read in `submit_sync` (the io_uring path has to be off for it, as goal 3 needs anyway). For an
  image file only, a file descriptor from Android can already be passed as the path
  `/proc/self/fd/N` without a patch: `tools/android-smoke/rust` does that (the engine opens the
  path again, read-only); it ran on the tablet in goal 3 ([works](works.md)). USB (goal 5) needs
  the source object.
- **Direction** (owner decision 2026-12-16, "read path and block-source hook"): the hook is our own
  patch in `patches/` first, offered upstream later, when the owner says so. Not built yet.
- File data is read by our own crate on the engine's public API (`tools/smoke-walk/src/read.rs`,
  the CLI's `read()` from `src/wrappers/io.rs` mirrored, a task ending without a result an error,
  not a panic); until 2026-12-16 the CLI's file was included by `#[path]`. The harness repeats two
  lines of upstream's build set-up: the `[patch.crates-io]` entries (`tools/Cargo.toml`) and the
  per-crate `RUSTC_BOOTSTRAP` of `bcachefs-tools/.cargo/config.toml` (`scripts/lib.sh`).
  `scripts/tools-sync.sh` (inside android-check.sh and host-smoke.sh) fails when either, or the
  version of a package of the engine's tree in the two lockfiles, differs from upstream's.

## G11: panic = "abort" and the JNI boundary
- **Status:** answered 2026-12-16 by the owner (decision "panic policy: catch, then poison"); built
  into the smoke-test library, not tried: no panic was forced, not run on the tablet.
- The app's library is built in our own workspace (`tools/`) with the default `panic = "unwind"`;
  upstream's `panic = "abort"` release profile does not reach it. A panic, on the calling thread or
  the engine thread, is caught and thrown as `EngineException`, and poisons the engine: every later
  call fails with a message naming the poisoning ([jni-boundary](contracts/jni-boundary.md)).
- A panic on one of the engine's own threads (RCU, shrinkers) is not caught by either and ends
  the process. A test that forces a panic is still missing.

## G12: the CLI is not checked for Android
- **Status:** unverified.
- `rsblkid` and `fuser` are dependencies of the `bcachefs-tools` crate (the CLI), not of the
  engine. The CLI was never checked for Android; its errors are known only from the first brief.
  The app needs the engine; whether it needs any CLI code (for example `bcachefs format` to make
  test images on the tablet) is open.

## G13: the read path's syscalls are not traced
- **Status:** open.
- `strace -f -c` on the host smoke test fails in the dev container:
  `strace: test_ptrace_get_syscall_info: PTRACE_TRACEME: Operation not permitted` (2026-12-15).
  So which syscalls the read path issues (to compare with [probes/seccomp.md](probes/seccomp.md)) is
  read in the code only (G1), not measured. What is measured: the image's descriptors are
  `O_RDONLY` (the harness reads `/proc/self/fdinfo`), and `io_uring_setup` is tried (the engine
  prints `no io_uring (Function not implemented (os error 38))`). Needs a host where ptrace is
  allowed, or the Android smoke test itself, where a killed call shows as SIGSYS.

## G14: hostile images are tested thinly
- **Status:** open.
- `scripts/host-smoke.sh` has three hostile copies. Both truncations stop at a size check before
  any metadata is read (`device_size_too_small at init/dev.rs:985`); garbage over the primary
  superblock is read from the backup (`successful read from backup`) and gives the right tree, and
  the copy stays unchanged.
- It also has two hostile trees in images of their own, both refused by the walk
  (`tools/smoke-walk`, `tools/host-smoke`) with a named error: a 1 PiB sparse file (the walk
  streams a file through one 1 MiB buffer, so its size is no memory problem; reading it would take
  far too long, so the harness refuses it up front as over its byte budget, `--max-bytes`, default
  64 GiB), and a directory cycle made by editing a dirent in an image without metadata checksums
  (the walk keeps the directories it has seen and stops at 256 levels). A checksummed image cannot be edited that way without
  recomputing the btree node's checksum, so the smoke image itself is not used.
- Corrupt btree nodes, extents, a corrupt `bi_size` under the harness's budget, or a short read in the middle
  of the image are not tested. Needs cases that reach those (for example garbage over a btree node
  found with `bcachefs list`), each expected to give an error, not a crash.
- Every test image is written by the userspace tools (`bcachefs format --source`), none by the
  kernel driver. A kernel-written image would be made once on a Linux PC by the owner; later, not
  now (owner, 2026-12-16).

## G15: uniffi is not used yet; the smoke test's JNI is written by hand
- **Status:** open, needs owner (licences): no decision yet; nothing is distributed. Decide before
  any publication (owner, 2026-12-16, "licences"). Inventory: [licences](licences.md).
- [jni-boundary](contracts/jni-boundary.md) prefers uniffi. The smoke test has one call
  (`Engine.readTree(fd): ByteArray`) over `jni-sys` (MIT OR Apache-2.0), because uniffi brings a
  bindgen step, JNA in the APK (LGPL-2.1 OR Apache-2.0) and its own crates (MPL-2.0), whose
  compatibility with the GPL-2.0 app the owner has not decided. The errors are one
  `EngineException` with a message, not the contract's kinds. Needs: the owner's word on those
  licences, then uniffi for the goal-5 boundary, with the error kinds.

## G16: no Kotlin gates
- **Status:** open.
- The pins exist now ([android-build](android-build.md)), but there is no Kotlin formatter or lint
  gate, and Gradle's own lint is not run. Needs: a pinned formatter (ktlint or ktfmt) and Android
  lint in a script, as code-quality.md's *Gates* section foresees.

## G17: the APK carries kotlin-stdlib (Apache-2.0)
- **Status:** open, needs owner: no decision yet; nothing is distributed. Decide before any
  publication (owner, 2026-12-16, "licences").
  Inventory of the APK and the library: [licences](licences.md).
- Any Kotlin APK bundles the Kotlin standard library, Apache-2.0. The FSF holds Apache-2.0 to be
  incompatible with GPL-2.0-only; the engine is GPL-2.0. The founding decisions chose Kotlin for
  the Android layer, so this is the owner's question, not a session's: whether the app is
  GPL-2.0-or-later, carries an exception, or something else. Nothing is distributed meanwhile.

## G18: the app's engine thread exited while registered with RCU
- **Status:** closed 2026-12-15 by d04a178.
- **Seen:** the second `scripts/android-smoke.sh` run on the tablet (at 2f457c2) read the right
  manifest, then the app died: SIGSEGV, null pointer, in liburcu's `call_rcu_thread` ->
  `urcu_memb_synchronize_rcu` -> `wait_for_readers` (`adb logcat -d -b crash`). Not G1's class.
- **Cause:** `linux_shrinkers_init()` registers its caller with RCU for the life of the process;
  the app called it on a Kotlin thread that then ended ([pitfalls](pitfalls.md)).
- **Fix:** the native library does all engine work on one thread of its own that never exits;
  the script fails when the app is gone 10 s after its result. The rule is in the
  [JNI boundary contract](contracts/jni-boundary.md) since 2026-12-16 (owner decision); the real
  app (goal 5) follows it.

## G19: no test image with a subvolume or snapshot, or from older tools
- **Status:** open.
- The kinds of `scripts/make-test-image.sh` (smoke, compressed, encrypted, many) cover one
  subvolume only. `bcachefs subvolume create` and `snapshot` work through an ioctl on a mounted
  filesystem (upstream `src/commands/subvolume.rs` at 11c35f7), and `format --source` fills subvolume
  1 only, so without a mount (test-images rule 3) there is no way to make one today. The walk also
  reads only the root subvolume (`tools/smoke-walk`): a snapshot's dirent would need handling.
  Needs: an offline maker built on the engine's subvolume code, or an image the owner makes with a
  mount (as the kernel-written one in G14), and the walk following subvolume dirents.
- An image from an older tools tag: `format --version` cannot be combined with `--source`, and
  building an older tag is a second full engine build at another pin. Not cheap; not made.
