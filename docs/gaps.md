# Gaps

Every known shortfall, numbered G1, G2, ... Numbers are never reused. Status is one of: *open*,
*unverified* (read in the code, not tested), *answered* (the question is settled, the fix may still
be open), *fix planned* (with the roadmap goal that carries it), *closed* (with the commit).
Items marked *needs owner* wait for a decision only the owner can make.

## G1: Android's seccomp kills on io_uring and keyring syscalls
- **Status:** closed 2026-12-15 by patches 0004 and 0005 (05c9753), proved by
  `scripts/android-smoke.sh` on the tablet at d04a178 ([works](works.md#android-smoke-test)): no
  SIGSYS. Probe: [probes/seccomp.md](probes/seccomp.md); cause, code paths and fix:
  [pitfalls](pitfalls.md#inside-an-app-io_uring-and-keyring-syscalls-kill-the-process-sigsys).
- Left: the keyring path of 0005 is not reached on the tablet (the app reads an unencrypted
  image). On the host the encrypted test image is read with the key passed to the engine's open,
  and without a key reaches `request_key` and fails cleanly ([works](works.md#host-smoke-test)).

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
  (1.100.0) applies; 66f0d49 (the pin since 2026-12-19) has none either. A pin bump can add one
  that wins. Since fix-3 (B1), `scripts/android-check.sh`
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
- **Status:** open: no scheduled canary. Hosted CI runs: CI, Build and CodeQL succeeded on GitHub at
  d95f325 (2026-12-21, read from the public Actions API on 2026-12-22). The local half,
  ROADMAP's "Before goal 5", is met (2026-12-19): `scripts/ci.sh` runs every gate that needs no
  device, and the canary ran end to end ([works](works.md#upstream-canary)).
- **Hosted CI, 2026-12-20** (owner decision that day, session g9-ci-sonarcloud), mirroring
  winbcachefs: `.github/workflows/ci.yml` (docs-check, keyutils-check, actionlint, lint.sh, the
  host `cargo check`, `engine-tests.sh` and `tools/` unit tests, host-smoke.sh; audit and SonarCloud called),
  `build.yml` (android-ndk.sh, android-check.sh, android-build.sh; the two APKs uploaded),
  `sonarcloud.yml` (`scripts/sonar-reports.sh`: clippy JSON and lcov of `tools/`,
  since 2026-12-24 with the tests that need images), `codeql.yml`
  (Rust, Java, Python, Actions; `bcachefs-tools/` ignored), `audit.yml` (cargo audit on both
  lockfiles, cargo deny on `tools/` by `tools/deny.toml`; no advisory ignored since G34),
  `dependency-review.yml`; `sonar-project.properties`; badges in README.md. Checked locally only:
  actionlint 1.7.12 with shellcheck 0.10.0 (no errors), cargo audit and cargo deny as the
  workflows run them (exit 0), `sonar-reports.sh`. Not covered: the Android smoke tests (tablet
  only), the canary. Engine jobs run on `ubuntu-26.04` (upstream's `format` refuses libblkid
  older than 2.40.1; 24.04 has 2.39.3). The Java glue goes to SonarCloud without classes
  (`sonar.java.binaries` an empty directory): fewer Java rules than with Gradle's classes.
- The canary exists and runs locally: `scripts/upstream-canary.sh` (scratch copy under
  `$ABFS/canary`, exit 1 is a warning about upstream); the pin move is in
  [android-build](android-build.md#moving-the-upstream-pin). Hosted CI and a scheduled canary are
  still missing.
- **Canary, 2026-12-16 at 4e07444:** upstream HEAD 66f0d49 (2026-12-15, 546 commits after the
  pin 11c35f7): patch 0001 conflicted in `Cargo.toml` (upstream rewrote its patch table).
- **Pin moved, 2026-12-19:** to 66f0d49 (v1.40.2, upstream HEAD that day). 0001 redone on the new
  table (it only adds linux-keyutils), 0008 rebased (upstream's `Opts` is `OptsGiven` in the
  signatures it touches), the rest apply unchanged; none is upstream. `tools/Cargo.toml` lost the
  num-traits entry and mirrors upstream's funty entry; `tools/smoke-walk` follows upstream's API
  ([works](works.md#engine)). Still missing: hosted CI and a scheduled canary.
- **Canary, 2026-12-19 at e30c4b3:** upstream HEAD 66f0d49, 0 commits after the pin: all 9
  patches apply, tools-sync, android-check and host-smoke pass (exit 0).

## G10: how the engine reads from a block source
- **Status:** open for USB only: S1-S4 built; the host reads through the trait (roadmap goal 2
  met); Android (S4) proved on the tablet 2026-12-19 at ccaa4a1 ([works](works.md)). A USB
  source (goal 5) is still to come.
- **Measured** (`scripts/host-smoke.sh`, [works](works.md)): the engine opens an image file by
  path itself and reads it correctly. `OpenFs::open` reaches `open_by_path` in
  `os/linux_user/blkdev.rs` from `read_super_and_backups` in `fs/sb/io.rs`, which asks for
  `BLK_OPEN_WRITE` unless `nochanges` is set (`read_only` alone still opens `O_RDWR`, and falls
  back to read-only only on EACCES). With `read_only` + `nochanges` the image is opened `O_RDONLY`
  (fdinfo flags `0o100000`), without `O_DIRECT` (the engine picks `nodirect_io` for it), and the
  journal is replayed in memory only. No patch was needed. So read-only depends on the one
  constructor that sets both options (`open_devs` in `tools/fs-read`; review R22): the
  [block-source](contracts/block-source.md#read-only) contract keeps it to one.
- **Not proved:** nothing of the [block-source](contracts/block-source.md) trait is in that path.
  The engine's IO is `preadv` on the `BlockDevice`'s own fd (`submit_sync`, or the io_uring), its
  size `fstat`/`BLKGETSIZE64`, its block size `BLKSSZGET`.
- **Where a hook would go** (not designed, not built): `BlockDevice` holds an `OwnedFd`; a source
  object in its place would be used by `open_by_path`, `capacity`, `logical_block_size` and the
  read in `submit_sync` (the io_uring path has to be off for it, as goal 3 needs anyway). For an
  image file only, a file descriptor from Android can already be passed as the path
  `/proc/self/fd/N` without a patch: `tools/android-smoke/rust` did that until S4 (the engine opened
  the path again, read-only); it ran on the tablet in goal 3 ([works](works.md)). USB (goal 5) needs
  the source object.
- **Direction** (owner decision 2026-12-16, "read path and block-source hook"): the hook is our own
  patch in `patches/` first, offered upstream later, when the owner says so. Designed in
  [plan-g10](agents/plan-g10.md) (owner decisions D1-D9, 2026-12-17). S1 built: patch 0006 adds
  `os/block_source/` (the trait, `SourceError` and `errno()`, range and geometry checks, `Aligned`,
  `bio::submit`), unit-tested, called by nothing yet. S2 built: patch 0007 backs a `BlockDevice`
  by a descriptor or a source (`open_source`, `EACCES` on `BLK_OPEN_WRITE`; `fd()` an `Option`;
  `submit_bio` hands a source's bios to `bio::submit`). S3 built: patch 0008 (`DevSpec::{Path,
  Source}`, `read_super_dev`, `OpenFs::open_devs`/`claim_devs`; old signatures unchanged),
  `tools/block-source` (`FileSource`), the one constructor (now in `tools/fs-read`); host-smoke reads every image
  through `FileSource` ([works](works.md#host-smoke-test)). S4 built: the app's `read_image(fd)`
  opens `FileSource::from_fd(fd)` (D7, `/proc/self/fd/N` reopened read-only; the caller's
  descriptor untouched) and walks it with `read_source`; proved on the tablet 2026-12-19 (android-smoke.sh, 14 entries). The engine's flush
  is an empty write with `REQ_PREFLUSH`; patch 0009 completes it on a source as a flush (D6), a
  write with data stays refused.
- File data is read by our own crate on the engine's public API (`tools/fs-read/src/read.rs`,
  the CLI's `read()` from `src/wrappers/io.rs` mirrored, a task ending without a result an error); until 2026-12-16 the CLI's file was included by `#[path]`. The harness repeats two
  lines of upstream's build set-up: the `[patch.crates-io]` entries (`tools/Cargo.toml`) and the
  per-crate `RUSTC_BOOTSTRAP` of `bcachefs-tools/.cargo/config.toml` (`scripts/lib.sh`).
  `scripts/tools-sync.sh` (inside android-check.sh and host-smoke.sh) fails when either, or the
  version of a package of the engine's tree in the two lockfiles, differs from upstream's.

## G11: panic = "abort" and the JNI boundary
- **Status:** answered 2026-12-16 by the owner (decision "panic policy: catch, then poison"); built
  into `tools/android-glue` (plan-goal5 S7), which the smoke library and the app use; a forced
  panic is tested on the host (`tools/android-glue/tests/poison.rs`), not on the tablet.
- The app's library is built in our own workspace (`tools/`) with the default `panic = "unwind"`;
  upstream's `panic = "abort"` release profile does not reach it. A panic, on the calling thread or
  the engine thread, is caught, becomes the call's error text (written to `result.error`), and
  poisons the engine: every later call fails with a message naming the poisoning
  ([jni-boundary](contracts/jni-boundary.md)).
- A panic on one of the engine's own threads (RCU, shrinkers) is not caught by either and ends
  the process.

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
  (`tools/smoke-walk`, `tools/host-smoke`) with a named error: a 1 PiB sparse file (8 or 1 TiB
  where the filesystem caps a file's size, as the hosted runner's ext4 does; the walk
  streams a file through one 1 MiB buffer, so its size is no memory problem; reading it would take
  far too long, so the harness refuses it up front as over its byte budget, `--max-bytes`, default
  64 GiB), and a directory cycle made by editing a dirent in an image without metadata checksums
  (the walk keeps the directories it has seen and stops at 256 levels). A checksummed image cannot be edited that way without
  recomputing the btree node's checksum, so the smoke image itself is not used.
- Single flipped bits in the dirents, inodes and extents nodes are tested since 2026-12-22
  (`tools/app/rust/tests/damage.rs`, G38), and since 2026-12-23 such nodes unreadable. Damaged interior nodes, other btrees, file data, more than
  one bit, a damaged encrypted image, a corrupt `bi_size` under the harness's budget, or a short read
  in the middle of the image are not.
- `scripts/engine-tests.sh` runs the tests that patches 0012 to 0021 bring and the block source's own (patches 0006
  and 0007), in `scripts/ci.sh` and in hosted CI. They make their own images.
- Every test image is written by the userspace tools (`bcachefs format --source`), none by the
  kernel driver. A kernel-written image would be made once on a Linux PC by the owner; later, not
  now (owner, 2026-12-16).

## G15: uniffi is not used; the JNI is written by hand
- **Status:** answered 2026-12-19 by the owner (decision E2): the boundary is hand-written over
  `jni-sys` (MIT OR Apache-2.0), for the app too, as
  [jni-boundary](contracts/jni-boundary.md) says. No uniffi, so no JNA (LGPL-2.1 OR Apache-2.0)
  and no MPL-2.0 crates; whether those licences fit was never decided and would be a question only
  if uniffi came up again.
- Any other licence question is settled before publication of an APK (owner, 2026-12-16,
  "licences"). Inventory: [licences](licences.md).

## G16: no Kotlin gates
- **Status:** open, the Java formatter only (Kotlin part moot since 2026-12-19: the app has no
  Kotlin, owner decision 2026-12-17). Android lint runs since session g5-s8-provider, in
  `scripts/android-build.sh`: `lintDebug` and `lintRelease` on `tools/app`, Gradle `--offline`
  (the lint artifacts are locked and verified like the build's), every warning an error, one check
  off (`ChromeOsAbiSupport`: arm64 only). The smoke app is not linted.
- The pins exist now ([android-build](android-build.md)), but the Java glue has no formatter.
  Needs: a Java formatter if the glue grows, as code-quality.md's *Gates* section foresees
  (code-quality.md still says no Android lint: a factual correction for the manager).

## G17: the APK carries kotlin-stdlib (Apache-2.0)
- **Status:** closed 2026-12-19 by the commit "android-smoke: the smoke test in Rust, Java glue, no
  Kotlin" (owner decision 2026-12-17, "drop Kotlin"): the app is Java glue and Rust, and its
  `debugRuntimeClasspath` is empty, so the APK carries no kotlin-stdlib and no
  `org.jetbrains:annotations`. The rest of the licence question (G15, the Rust crates) stays
  before any publication. Inventory of the APK and the library: [licences](licences.md).
- Any Kotlin APK bundles the Kotlin standard library, Apache-2.0. The FSF holds Apache-2.0 to be
  incompatible with GPL-2.0-only; the engine is GPL-2.0. The founding decisions chose Kotlin for
  the Android layer, so this is the owner's question, not a session's: whether the app is
  GPL-2.0-or-later, carries an exception, or something else. Nothing is distributed meanwhile.
- **Direction** (owner, 2026-12-16, "if the app leaves Kotlin, Rust with egui"): if the app leaves
  Kotlin over this question, the UI becomes Rust with egui plus a minimal Java glue (USB
  permission, file picker), not Java Views. Kotlin stays while it is thin and easy to replace;
  its growth is reported to the owner (AGENTS.md section 2).

## G18: the app's engine thread exited while registered with RCU
- **Status:** closed 2026-12-15 by d04a178: the native library does all engine work on one thread
  that never exits, and the script fails when the app is gone 10 s after its result. Cause and
  fix: [pitfalls](pitfalls.md#a-thread-registered-with-rcu-must-not-exit-registered-sigsegv-in-wait_for_readers);
  the rule: [jni-boundary](contracts/jni-boundary.md) (owner decision 2026-12-16).

## G19: no test image with a subvolume or snapshot, or from older tools
- **Status:** open.
- The kinds of `scripts/make-test-image.sh` (smoke, compressed, encrypted, many) cover one
  subvolume only. `bcachefs subvolume create` and `snapshot` work through an ioctl on a mounted
  filesystem (upstream `src/commands/subvolume.rs` at 66f0d49), and `format --source` fills subvolume
  1 only, so without a mount (test-images rule 3) there is no way to make one today. The walk also
  reads only the root subvolume (`tools/smoke-walk`): a snapshot's dirent would need handling.
  Needs: an offline maker built on the engine's subvolume code, or an image the owner makes with a
  mount (as the kernel-written one in G14), and the walk following subvolume dirents.
- An image from an older tools tag: `format --version` cannot be combined with `--source`, and
  building an older tag is a second full engine build at another pin. Not cheap; not made.

## G20: the file read is a copy of the CLI's
- **Status:** open.
- `tools/fs-read/src/read.rs` mirrors the CLI's `read()` in `src/wrappers/io.rs` (at 66f0d49),
  with `MAX_IO_SIZE`, because upstream's lives in the CLI crate, not in `bcachefs-kernel`, which
  is all we link (G10). A fix upstream makes there is not picked up by our copy (review-goal4
  finding 9).
- Proposed fix (not built): a patch in `patches/` that moves `read()` and `MAX_IO_SIZE` into
  `bcachefs-kernel`, the CLI calling it from there, offered upstream with the block-source series
  (G10); then `read.rs` goes and fs-read calls the engine's.
- Closed 2026-12-24 (plan-damage D3): `read.rs` keeps the engine's `BchError`, and a failed call says
  why (`abfs_fs_read::Cause`): *damaged* (wrong checksum, does not decompress, marked bad), *medium* (a
  SCSI sense key 3 from the stick), *gone*, *other*. The cause is
  put together from the engine's error, the source's own error and the engine's error counts. The app has it as the kinds `Damaged` and `Gone`, and `AppError::cause` for a bad
  sector, whose kind stays `Io` (review-goal5 finding 17).
- After the review of D3 (2026-12-24): data is *damaged* only if it is wrong again when read again; a btree node that arrived
  wrong is *damaged* too, for a folder and for an open that is refused; the source's own timeout and refusal are the kinds
  `Timeout` and `Refused`.
- Still open there: an image file's bad sector is *other*, as the system says only `EIO`; so is any sense key but 3.

## G21: the smoke app's activity is no model for the real app's
- **Status:** fix in place for the app (session g5-s8-provider), which has run on the tablet since
  2026-12-20 ([works](works.md#provider-smoke-test)); a rotation during a read was not tested. In
  `tools/app` the work has one owner (`UsbVolumes`, one worker thread for the process; a
  configuration change only reads the status again), the provider is guarded by
  `MANAGE_DOCUMENTS`, the launcher activity only shows the status and asks for permission, and the
  debug-only image activity needs `DUMP` (`scripts/android-build.sh` checks the provider's guard and
  that the debug parts are absent from the release APK). The smoke app keeps both shortcomings.
- `SmokeActivity` starts a read in `onCreate` on a thread of its own: a configuration change
  (a rotation, say) recreates the activity and starts a second read, while the first thread keeps
  the old activity. Harmless for one smoke run; the real app needs one owner of the work, which
  outlives the activity and is not started twice.
- The activity is exported with no permission (`scripts/android-smoke.sh` starts it with
  `am start`), so any app on the device can start a read. The real app's entry points (activities,
  the DocumentsProvider, anything reachable by an intent) must not be exported without protection.

## G22: the engine's stderr is lost in an Android app
- **Status:** closed 2026-12-19 by 7610fde (owner decision 2026-12-19, review-goal4 finding 18);
  the line splitting is tested on the host, the pump is built for Android but not yet run on the
  tablet.
- A block source's error detail (path, offset, OS error: `tools/block-source/src/file.rs`) and the
  engine's own messages (patch 0007's "read-only source:") go to stderr only; the engine sees an
  errno. An app process's stderr is not kept (not measured on the tablet), so the one message that
  says what failed is lost.
- Fix: the JNI library sends its process's stderr to logcat with a pipe pump, `rustix` as a
  direct dependency.
- Since 2026-12-24 (plan-goal6 S3) the newest lines are also kept in memory and are part of the report (`api::report`). The engine's messages can hold
  names of files and pieces of what is in them, so only the full report has them. Left: they are lost with the
  process (Q4, decided); a disk that causes very many errors pushes out the older messages, and the app's own older lines if each
  error is also one of ours, which the report counts; `MainActivity` asks for its text on the thread that opens disks, so a report asked for there
  would wait behind an open that hangs; off Android stderr is not collected, so the host tests feed that path by
  hand; nothing of it has run on the tablet, the system properties among it.

## G23: no USB mass-storage source
- **Status:** closed 2026-12-20: `UsbDisk` over usbfs in `tools/block-source` read the owner's stick
  on the tablet, equal to its manifest, and a pull gave a clean error
  ([works](works.md#usb-smoke-test), ROADMAP goal 5). Design:
  [plan-goal5](agents/plan-goal5.md) section 2; the `ENOMEM` of the first run:
  [pitfalls](pitfalls.md#a-large-usbfs-bulk-transfer-fails-with-enomem). Left: G28, G31, G32.

## G24: the USB path inside an app is not measured
- **Status:** answered 2026-12-20 on one tablet and one stick ([probes/usb.md](probes/usb.md),
  [works](works.md#usb-smoke-test)). On the TB336FU with Android 16, the app's own usbfs ioctls
  read the descriptors, unbind the kernel driver and claim the interface, and neither seccomp nor
  SELinux refuses them. The whole stick reads at 15 entries, 140517594 bytes in 8.108 s, and
  matches the manifest. A pull mid-read gives `EPROTO` on the transfer and on the reset
  recovery, then a clean `data_read_io_err` from the walk. The app survives.
- Still open: the time from the pull to the error (only 29 s from the script's prompt, which
  includes the owner); a pull during the open or a btree read; other sticks, kernels and Android
  versions; the provider app's unplug path (S9).

## G25: the engine is read only by a walk
- **Status:** closed 2026-12-20 by session g5-s6-fs-read (plan-goal5 S6): `tools/fs-read`'s
  `Volume` (label, UUID, `stat`, `read_dir`, `read_at`, `read_link` by `(subvol, inum)`), tested
  on the smoke image through a `FileSource` and through the USB sim; smoke-walk's walk is built on
  it, its manifests unchanged ([works](works.md#host-smoke-test)).
- `tools/smoke-walk` read a whole tree in order. A DocumentsProvider needs random access: stat,
  a directory's entries and a file's bytes at an offset, by `(subvol, inum)`, and the label and
  UUID. Not yet: a directory's entries are collected whole, not streamed (choices 2026-12-20);
  only the root subvolume's tree is tested (G19).

## G26: no app and no DocumentsProvider
- **Status:** closed (session g5-fix-java-docs, 2026-12-21, goal 5 checked): the app
  (`tools/app`, Rust in `tools/app/rust`, minimal Java) shows a USB stick through the
  DocumentsProvider; on the tablet `usb-provider-smoke.sh --phase both` exit 0, 2026-12-20
  ([works](works.md#provider-smoke-test)); review-goal5's 27 findings settled. The fixes of
  review-goal5 A (document handles) and B (symlinks to directories) are proved on the host only.
- Was: only the smoke app existed; the [documents-provider](contracts/documents-provider.md)
  contract had no code and no check. Related: G21 (one owner of the work; protected entry points).

## G27: partition tables are not read
- **Status:** open, on the roadmap beside goal 6 (owner decision 2026-12-20: the MVP reads
  whole-disk sticks only, E6).
- A source is read from byte 0 as one filesystem. A stick with an MBR or GPT and bcachefs in a
  partition is not found. Needs read-only MBR and GPT parsing as a source over a byte range.
- Since 2026-12-24 the app says that such a stick has a partition table and that this version reads only disks
  without one ([plan-goal6](agents/plan-goal6.md) 4.2). It does not look into the partitions.

## G28: only LUN 0 of a USB device
- **Status:** open (plan-goal5 2.1).
- A card reader shows several LUNs; the MVP reads LUN 0 and logs the count.

## G29: the roots last only as long as the app's process
- **Status:** open: a service is written, never run (plan-damage D9; owner decision 2026-12-22, Q6).
- Android may kill a background process that no client holds; an open volume and its root go with
  it. Not measured. `DiskService` (`connectedDevice`) is there to prevent it while a disk is open. Not if Android refuses it, as when the user left
  our app before the disk was open, or set its battery use to "Restricted": then all is as before until our screen is opened again (plan-damage section 11).
- To see on the tablet: that the service starts with a stick, also one allowed without a question, and that it ends with the unplug.

## G30: Android may offer to format an unsupported USB disk
- **Status:** answered 2026-12-20 for the TB336FU, Android 16 ([probes/usb.md](probes/usb.md)).
  Vold lists the whole-disk bcachefs stick (`disk:8,48`) but makes no volume for it, and
  `UsbHostManager` logs its removal on unplug. The owner saw no setup or format notification
  when it was plugged in (observation, not a log line: the runs started with the stick in).
  Other Android versions and vendors are not measured. Owner decision 2026-12-20: the app takes
  over the stick and detaches usb-storage; no NotificationListenerService in the MVP.
- The system's own handling of a mass-storage device (the kernel driver, vold, a "set up" or
  format notification) is outside our app. The owner's test stick must never be set up or formatted
  by the system; the procedure in plan-goal5 3.4 says so.

## G31: USB storage that is not BOT with SCSI transparent
- **Status:** open (plan-goal5 2.1, 2.2).
- Refused as unsupported in the MVP: UAS-only devices, CBI and UFI, RBC, a device that needs START
  STOP UNIT to spin up, a block size that is not a power of two of at least 512, a device of
  more than one configuration (usbfs claims an interface of the active one, which is not asked;
  `GET_CONFIGURATION` would add a control request to block-source layer 5; review-goal5
  finding 5).

## G32: a filesystem over several USB devices
- **Status:** open.
- The engine opens several members (`open_engine` takes a list), but the app opens one device per
  volume. A multi-device bcachefs over a hub is not read.

## G33: a symlink to a directory is listed but does not open
- **Status:** closed (session g5-fix-g33, 2026-12-21, owner Q2 = a): the row of a symlink to a
  directory carries the target directory's id under the link's name, so it lists; `isChild`
  answers by the target's own directories. Proved by the app's image test on
  `make-test-image.sh --kind links` ([works](works.md)), and by the owner's eyes on the tablet, 2026-12-24.
  The trees of `usb-provider-smoke.sh` still have none (its `provider_view` refuses one).
- Was: found by reading the code in session g5-s9c-finish, 2026-12-20; not run.
- `registry.rs`: `Open::row` shows such a symlink with `MIME_TYPE_DIR` under the symlink's own
  id, but `Open::children` stats that id without following it and answers `NotADirectory`. No
  test tree has one (`tests/image.rs`, `usb-provider-smoke.sh`'s `provider_view` fails on one).
  A fix must also decide what `isChildDocument` answers below such a link (documents-provider.md,
  *Trees*: today the link's target's entries are below the target's directories only).

## G34: advisories in the pinned crates
- **Status:** closed 2026-12-21 by 67459e6: patch 0010 and `tools/Cargo.lock` pin ctutils 0.4.4, rustix 1.1.6 and
  serde_json 1.0.157, past the public RustSec advisories (owner decision that day). `cargo audit` on both lockfiles and
  `cargo deny` on `tools/` pass with no ignore ([works](works.md#ci)). `scripts/tools-sync.sh` requires the two
  lockfiles to agree, so such a bump is made in both.

## G35: one damaged directory entry fails its whole listing
- **Status:** closed 2026-12-25 (session damage-d5; the owner decided on 2026-12-22 that a damaged folder opens); not compiled or
  run when this was written.
- `Volume::list_dir` (`tools/fs-read/src/lib.rs`) leaves out an entry that cannot be read or whose lookup fails, goes on behind it
  and behind a node of the folder that cannot be read, and says what is missing; the app marks the folder and warns above its entries. It is an error only if nothing of
  the folder can be read or the device fails as a whole. `Volume::read_dir` gives all entries or an error, as before.

## G36: `known` map in `registry.rs` grows unbounded while a volume stays open
- **Status:** open (review-goal5 finding 9; tracked as a gap per owner decision 2026-12-22; not
  measured yet).
- `Open::known` (`tools/app/rust/src/registry.rs`) keeps every entry listed during a volume's open
  lifetime so lookups and `isChildDocument` stay fast, and frees them only when the volume closes.
  Browsing a very large filesystem could use noticeable RAM on Android. Measure memory use on a
  large tree (e.g., 10k–100k entries) before deciding whether to bound or evict entries without
  breaking `isChildDocument`.

## G37: the engine patches 0011 to 0021
- **Status:** notes kept outside the repository. The patches are in `patches/`, their tests run in
  `scripts/engine-tests.sh` ([works](works.md#engine)).

## G38: which damage the app notices, and what it cannot notice
- **Status:** a file that cannot be trusted does not open (plan-damage D2), a folder that misses entries is marked, and the
  app's screen tells the state of the whole disk (plan-goal6 S1). The app keeps a list of the files and folders refused or not
  completely read, and the screen has their numbers (plan-damage D4); no text names them yet (D10). Other apps are warned in
  the listings and beside the disk's name (plan-damage D5; tested on the host, not yet on a device).
- **What is known of a volume** (`tools/fs-read/src/damage.rs`, `api::damage`; sticky until the volume closes,
  looked at after the open and after every call). `Damage::state()` is one of three, and from *unread* on an
  answer may be incomplete or wrong:
  - *nothing met*: not a promise that the disk is healthy;
  - *unread*: a read of the device failed, and nothing says damage. The disk may be sound (a cable, an unplugged
    stick) or have a bad sector. Also when only one file's data could not be read;
  - *damaged*: recorded on the disk before the open, or found while reading; also once a file, a folder or the open was refused
    as damaged. Wrong file data that was right when read again is no sign, at most a line in the log. After a failed read only the kinds that
    bytes which did arrive can cause count as damage (a list, decided for each kind of this pin).
- **One file or folder** (`tools/fs-read/src/trust.rs`: `Volume::doubt`, `Volume::doubt_of_entry`; `api::doubt`, for a file or
  folder without opening it): *damaged*, *unverified*, *unread*, or none. `api::open` refuses the three as `Damaged`,
  `Unverified`, `Unread`, before a handle exists. Which nodes count: [choices](agents/choices.md), 2026-12-23.
  - **Held back though right:** one marked node holds back every file it leads to, on a small disk all of them. A node of entries or extents that
    cannot be read also holds back the folder or file whose keys end right before it, and an empty one whose
    keys would be there, as nobody can tell that they have none in it; one of inodes holds back only its own.
  - **A symlink listed as a folder is a way to it:** its entry, inode, text and what it passes are judged for every file below
    that folder, whichever name the app came by.
  - **A folder that misses entries:** an entry whose row fails, or a symlink with a lost target, is left out, logged, and
    `api::doubt` of the folder says so; the files listed beside it open. The mark is that of the last listing, so
    before one it says nothing.
  - **A size change that its writer did not finish:** a half-moved insert or collapse of a range is *damaged*; a truncate
    opens, its data past the new end left alone.
  - **An open file is judged again** when an error was met since, before the bytes of that read are given out.
  - **A key of a snapshot that there is not** (of an entry, an inode or an extent) counts as damage of the disk. The folder with such an
    entry is *damaged*, as names may be missing; a file with such a key is *unverified*, as the key may be a newer one than what is seen
    or one that only another subvolume saw. A folder whose inode has one may be listed with an older date: the disk's line is above the
    entries of that listing. A file's row with an older date or size has no line before the file is judged. It is not looked for
    where the journal could not be read whole, as the snapshot may then be a newer one; nor behind a node that cannot be read, which is
    damage by itself; nor in the extended attributes. A lookup that finds no entry, as for a symlink's target, looks for such a key only at
    the place that the name's hash gives: if another name has that place, the key is noticed when its folder is listed. Then the disk
    counts as damaged; the folder of the symlink, which is left out, does not say that it misses one.
    A lookup that does find an entry does not look for such a key: if the newest version of the entry is one and an older version is seen,
    a symlink that passes there leads to the older file, until that folder is listed. Found by reading, not seen.
  - **A key of a snapshot that is marked as deleted** is not noticed: the snapshot is still there. Not tested: a disk on which an older
    version left keys behind when it deleted a snapshot. By reading, such keys count as damage of the disk here, though nothing that a
    subvolume sees is missing.
  - **An entry that leads to another file** is noticed when the file remembers another name; not if it remembers none.
  - **Cost**, on the PC, at each open and not kept: a 1 GiB file in
    64k extents 10 to 11 ms, with 262,144 extents 147 ms (the review measured 12 to 21 and 159 to 252 ms); a small file about
    15 microseconds, each of its entries about as much. The look for keys of a snapshot that there is not added about 2 ms to the
    52 ms of a file with 262,144 extents (another PC than the numbers before); a file with keys of several snapshots is walked twice. Not measured on the tablet.
- **One bad transfer can still look like damage:** file data and a refused open are read once more, a btree node of an open
  volume is not. One that arrives wrong once counts as damage until the volume closes. Reading it again is not built.
- **What other apps are told** (plan-damage D5), and what they are not:
  - **A copy of a folder that misses entries reports success:** Android's Files app does not look at the warning while it copies
    (plan-damage section 5). A provider could only refuse the whole listing, and the owner decided that a damaged folder opens. Only our
    own notification can say it: it has the counts, "folders may miss entries" among them (D9), but not that a copy was made.
  - The warning above a folder's entries is of what is known when it is listed. If the disk gets worse, open folders are listed again;
    an entry left out of one folder alone, by damage in a file's data, is told in the next listing of that folder.
  - **A small window:** if the disk gets worse after our provider has answered and before Android has set the address to watch on the
    answer (`Provider.queryChildDocuments`), or the other app watches it, that folder is not listed again for it. It has the line at its
    next listing; the line beside the disk's name has the same window. Found by reading, not seen.
  - Of a disk plugged in again, damage known from before is beside its name at once, above its folders only once it is met again or if
    the disk itself says so.
  - Not seen on a device: how the lines look and whether they are cut off, and how soon an open folder shows a new one.
- **What the app cannot notice:**
  - **damage under a checksum that fits:** it is what the disk says, so only what makes no sense is noticed. A name, a date,
    a size or a file's content can then be another one, also by a key that names another snapshot that is there. The damage test holds each such case to four named limits;
  - **data stored without checksums:** wrong bytes give no error. A disk without metadata checksums (not the default) says
    as little of its metadata;
  - a name missing from a folder when nothing speaks of it: an entry whose key is gone is one;
  - a file asked for by its id before any folder listed it is judged without its folder entry;
  - damage in what was not read yet, and what shows only while the filesystem is closed (it is in the log);
  - a superblock read from its backup copy, and kinds of error that the superblock says to be silent about;
  - with an image opened by its path (`open_engine_path`, tools only) not every failed read. The app opens block sources.
- **The list** (`api::losses`): a byte copy of a disk goes on with the list of the original, as nothing on it differs. A file or folder
  whose inode is lost, asked for by an id from an earlier open before its folder is listed, is `NotFound` and not in the list:
  nothing tells it from a made-up id. The list has only what some app asked for, so always "so far". A file that a later read gave whole stays in it, also
  if one bad transfer was the reason. How many bytes are missing it says only of a file read in the rescue place, "at least" if not to its end. It is lost with the process (G29).
  Its memory at the bounds is not measured.
- **What the rescue read does not give** (plan-damage D6, `Volume::rescue_at`; the app's rescue place, D8, reads with it):
  - a file whose inode, or the way to it, cannot be read;
  - the place of an extent that is gone without a trace: only a number for the whole file (`Volume::missing`), which can include
    space that was only set aside; and no number where something on the way failed its checks and a part of the file is reserved
    or not written yet, as lost data may then make no difference;
  - a word about wrong bytes in data stored without checksums;
  - what lies behind a pointer to a bucket used again since: an error, not a gap;
  - a bad sector of an image file: the system says only EIO, so it is an error. Of a stick it is told by the sense key;
  - shared data that a writer once marked as not found, also if it is there again;
  - an answer in a known time: a call of 128 KiB can take up to 256 single reads on the one engine thread, each of a bad
    sector two tries of the device; the seconds are not measured, and other calls wait;
  - what one bad transfer of a btree node hid, until the volume is closed and opened again.
- **What the rescue place does not show** (plan-damage D8, `api::set_rescue`): it has every folder, as nobody knows which have damaged files. Damage in a file's data is known only once some app has read the
  file, so without "all files" a damaged file that nobody tried is missing from it. A folder open in another app is not listed again when a
  further file is found damaged, only when the disk as a whole is known to be worse or the switch changes. A bad sector told only as EIO, as of an image file,
  is an error there too. A listing there judges each file, for at most 10 s, then the rest is called `incomplete`, sound ones too. The damage test took about 45 microseconds a file on the dev container; how long it takes
  in a large folder of a real disk is not measured, nor one of a file with very many hard links. That a leaf of the extents which left the memory comes
  back with a part missing while a file is copied has a unit test only, as no test can make the engine forget a node. A file whose own name
  already has such a number and word in it can still have the name of another one. The number is given by a listing: asked for by its id before the
  first one, such a file has the name without it, and another one afterwards. A file's name says what was known at the listing: one called whole or unverified whose read fails is `incomplete`
  from the next listing on.
- **The option "Open unverified files too"** (plan-damage D12, `api::set_unverified_too`) can give
  out a wrong file, as it says itself. Two kinds have no sign of their own: a part that was overwritten in the same size, if the newer extent
  is lost with a damaged node, reads as the old data; and a file whose range was being inserted or collapsed when its writer
  stopped, if the damaged node is the one that noted it and the note is lost. It does not open a file with something unread on its own way,
  nor one with a damaged node on the way to its data if its sector sum would not tell that extents are lost, which would read as zeroes: the
  inode says that the sum is not kept up, or a part of the file is reserved or not written yet.
- **Encrypted disks:** that a *damaged* file stays refused is not shown for them. The damage test cannot make a key go in an encrypted image,
  as it does not decrypt, so it has 0 such cases there; it marks nodes only.
- **What does not open:** a disk whose tree of snapshots is lost; and a disk not shut down whose superblock lists no
  journal, if its journals take more than 64 MiB (below that `read_entire_journal` opens it; choices, 2026-12-23).
  A journal in which no flush has a good checksum is kept in memory whole, up to 1/128 of the device: not measured.
- **Not used as a sign:** the device's checksum counter, as the torn journal entry of a normal unplug adds to it.
- **"Found" can also be an inconsistency that harmed no answer:** in the test many cases have the damage known and every
  answer right.
- **Not tested:** the kinds of damage G14 lists, a filesystem over several devices (G32), and of a folder listed in part: a node of its
  entries between root and leaves (the largest image has none), a subvolume whose own node cannot be read, and entries of other snapshots
  at the end of an unreadable node (no image has several nodes of subvolumes, or snapshots).

## G39: the `errors` option of a disk
- **Status:** closed 2026-12-24 (session d3-fix): the open sets `errors=fix_safe` in `open_devs` (`tools/fs-read`), so every disk is
  read under the same one, whatever it has stored. The damage test reads images with each of the four values stored, sound
  and damaged, and compares the answers. Notes are kept outside the repository.

## G40: what the egui screens do not do yet
- **Status:** open (sessions s4, s5, s6). Code: `tools/ui`, `tools/app/rust/src/screen.rs`, `view.rs`, `settings.rs`, `UiView.java`,
  `MainActivity.java`.
- **Never run on a device:** the OpenGL drawing, touch, Back, bars and cut-outs, a lost context (first run: plan-goal6 S7).
- **No picture, and no text either,** if Android makes no surface for OpenGL: `GLSurfaceView` only logs that and waits, so nothing tells
  the app. And a view whose OpenGL context is not the newest one draws nothing, but `GLSurfaceView` still shows its buffer, whatever is in
  it. Neither was seen; both found by reading (review of S5).
- **Actions, built and never seen on a device:** whether the tablet's Files app opens at the disk; the share sheet, and whether each app
  takes a report of 96 KiB. How long a frame of the longest report takes on a device is not measured.
- **The warning about a refused file waits in our app:** the message of the failed open names the app, and a notification leads there (plan-damage
  D9). Without the permission for notifications only the message does, and the other app may not show it. A file that is open from before the option has to be opened again; the other app gets only an error number for a
  failed read, so the sentence that says so is in the log alone. A refusal is forgotten when Android ends the process (G29). The warning does not name the file. The plain text
  that replaces the screens if they cannot be drawn has one line of the warning, and no settings.
- **The rescue of damaged files on our screens** (plan-damage D8), never seen on a device: whether the Files app opens at the place, and
  whether it has it in its side menu at once after the press. The warnings about a refused file do not say which file it is, and offer the rescue of its
  disk alone; of two files of one kind refused one after the other only the newer one's waits behind the line on the first screen. A damaged
  file whose inode is lost brings no warning, as the rescue place does not have it: it is in the disk's list and count. "Show all files" is kept for one open of the disk, until Android ends the process or our
  screen is made anew.
- **The two notifications** (plan-damage D9, `notices.rs`, `DiskService.java`), never seen on a device:
  - how they look, that the one of the disk comes at once (Android may hold it back for some seconds), and whether "Open" reaches the disk in the Files app. If
    no app takes it nothing happens, where our screen's button would say what to do;
  - **a stick that we cannot read has none**, though the decision (2026-12-22, Q6) wants its file system named there: nothing of it is held open,
    so the service would keep the app running for nothing. Our screen names it;
  - the one of a refused file makes no sound and does not pop up. It does not say which file or disk, nor that several were refused. One about an unverified file goes only with
    the last disk, as the refusal does not carry its own. Swiped away, it is back for another refusal, ten seconds after it was shown at the earliest;
  - if the user left our app with the warning before a rescue open, the tap leads to that one; the one about the refused file waits behind its line on the first screen;
  - turned off by the user during a copy, or swiped away (Android 14 allows that for the one of the disk): whether the service goes on is not tried. With the battery use
    "Restricted" Android gives us no service; the app sees that and asks for it again when it comes to the front;
  - the damage of a disk that was pulled out is on our screen only, not in a notification;
  - if the drawing of the screens failed, the question for the permission does not come, and the tap leads to the plain text: a line says that a file was refused, not how to
    open it. The line stays until the process ends. The question comes a second time if it was closed without an answer, not a third.
- **Settings:** a version of the app that has others does not read the file of the one before and begins with the defaults. If the process
  ends in the moment between a press and the end of the write, the earlier settings or the defaults are back; the option for unverified
  files stays on only if it ends before the old file is removed, the first thing done after the press.
- **Letters:** one font file is used. A name in a script it lacks shows boxes. It is the first of Roboto and a few others that the
  device has; with none of them the app shows the plain text.
- **Languages and screen readers:** English only, all texts in `tools/ui/src/texts.rs`, except the reasons of errors, which come with
  the error, and the words in a report. TalkBack cannot reach the buttons (plan-goal6 1.4); it reads the
  status text for the whole view, as it was when a disk was last opened, refused or closed or the app came to the front.
- **The licences' own texts** are not in the app, only the names of the parts and their licences.
- **The report on a page** (decision of 2026-12-25, `tools/ui/src/report.rs`): tested on the host, not yet on a device. No search in it, by the
  decision. If the width changes while it is read, by turning the device, its lines are measured anew and the place is lost: it begins
  near its top. The button "Share the report" in the settings is still there and shares a new report that nobody has read.
- **News** of a disk is seen within half a second, not at once: the screen at rest looks for it, as Rust does not call Java.
- **The tests' font** is Ubuntu Light: widths on a device differ, and nothing was measured there.
