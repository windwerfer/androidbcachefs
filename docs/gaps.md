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
  `sonarcloud.yml` (`scripts/sonar-reports.sh`: clippy JSON and lcov of `tools/`), `codeql.yml`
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
  the CLI's `read()` from `src/wrappers/io.rs` mirrored, a task ending without a result an error,
  not a panic); until 2026-12-16 the CLI's file was included by `#[path]`. The harness repeats two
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
- Damaged journal entries, btree roots and superblock sections are tested in the engine's own tests,
  which patches 0012 to 0019 bring, damaged child pointers in the one of 0020, a half-written journal entry in that of 0021 (G37). They make their own images. `scripts/engine-tests.sh` runs
  them and the block source's own (patches 0006 and 0007), in `scripts/ci.sh` and in hosted CI.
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
- `read.rs` turns the engine's error into text, so the app calls every failed data read `Io` and
  learns of a gone device only by reading it again (review-goal5 finding 17); with the move, keep
  the engine's `BchError` and its errno.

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

## G28: only LUN 0 of a USB device
- **Status:** open (plan-goal5 2.1).
- A card reader shows several LUNs; the MVP reads LUN 0 and logs the count.

## G29: the roots last only as long as the app's process
- **Status:** open, needs owner (plan-goal5 E10).
- Android may kill a background process that no client holds; an open volume and its root go with
  it. Not measured. A foreground service would keep it, at the cost of more Java and a
  notification.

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
  `make-test-image.sh --kind links` ([works](works.md)). The tablet's trees still have none
  (`usb-provider-smoke.sh`'s `provider_view` refuses one).
- Was: found by reading the code in session g5-s9c-finish, 2026-12-20; not run.
- `registry.rs`: `Open::row` shows such a symlink with `MIME_TYPE_DIR` under the symlink's own
  id, but `Open::children` stats that id without following it and answers `NotADirectory`. No
  test tree has one (`tests/image.rs`, `usb-provider-smoke.sh`'s `provider_view` fails on one).
  A fix must also decide what `isChildDocument` answers below such a link (documents-provider.md,
  *Trees*: today the link's target's entries are below the target's directories only).

## G34: advisories in the engine's pinned crates
- **Status:** closed 2026-12-21 by 67459e6 (patch 0010 and `tools/Cargo.lock`: ctutils 0.4.4,
  rustix 1.1.6, serde_json 1.0.157; owner decision that day) and the commit that dropped the
  ignores from `tools/deny.toml` and `.github/workflows/audit.yml`. `cargo audit` on both
  lockfiles and `cargo deny` on `tools/` pass with no ignore ([works](works.md#ci)). Found by
  `cargo audit` and `cargo deny` in session g9-ci-sonarcloud, 2026-12-20. As it was:
- `tools/Cargo.lock` and `bcachefs-tools/Cargo.lock` (upstream 66f0d49 plus `patches/`) pin
  ctutils 0.4.2 (`RUSTSEC-2026-0385`, non-constant-time mask generation; fixed in 0.4.4) and
  rustix 1.1.4 (`RUSTSEC-2026-0486`, unsound, a warning for cargo audit; fixed in 1.1.6).
  Upstream's lockfile also pins serde_json 1.0.150 (`RUSTSEC-2026-0649`, `-0650`, `-0659`; fixed in
  1.0.157), which only upstream's CLI uses (host-smoke.sh builds it to write test images; not in
  the app).
- `tools/` cannot move alone: `scripts/tools-sync.sh` requires the engine's packages at upstream's
  versions. The way out: a lock patch in `patches/` that bumps the three in upstream's
  `Cargo.lock` (as winbcachefs did), `tools/Cargo.lock` the same, then the ignores in
  `.github/workflows/audit.yml` and `tools/deny.toml` dropped; or a pin move past them.

## G35: one damaged directory entry fails its whole listing
- **Status:** open (review-goal5 finding 16, found by reading the code; recorded by session
  g5-fix-fs-read, 2026-12-21; no damaged image tried).
- `Volume::read_dir` (`tools/fs-read/src/lib.rs`) looks each name up and fails the listing on the
  first lookup that fails, so a directory with one bad dirent cannot be opened at all, and the
  provider shows none of its entries. Skipping and logging the bad entry instead would be a
  partial listing; whether the app may show one is the owner's call.

## G36: `known` map in `registry.rs` grows unbounded while a volume stays open
- **Status:** open (review-goal5 finding 9; tracked as a gap per owner decision 2026-12-22; not
  measured yet).
- `Open::known` (`tools/app/rust/src/registry.rs`) keeps every entry listed during a volume's open
  lifetime so lookups and `isChildDocument` stay fast, and frees them only when the volume closes.
  Browsing a very large filesystem could use noticeable RAM on Android. Measure memory use on a
  large tree (e.g., 10k–100k entries) before deciding whether to bound or evict entries without
  breaking `isChildDocument`.

## G37: engine bugs on damaged disks, shared with the other ports
- **Status:** E1, E2 and E4 to E9 of `docs/engine-findings.md` in `bcachefs-test-images` are fixed here by
  patches 0011 to 0020, winbcachefs' 0004 to 0013 (2026-12-22, 0020 on 2026-12-23), E15 by 0021, our own. E3 (damaged keys dropped while a
  read reports success) is open in the engine and detected beside it (G38).
- Before the patches our own read path was affected ([works](works.md#engine)):

| Bug | Our patch | Before it |
|---|---|---|
| E1, a journal replay freed at another alignment than allocated | 0011 | the free is wrong on every unclean disk; glibc hides it, and no effect on Android is known |
| E2, a superblock section that does not fit | 0012 | panic, `sb/io.rs:353` |
| E4, a member's first bucket past its last | 0013 | the superblock is accepted; our one-device images still ended in an error |
| E5, journal keys and roots of a btree id there can't be | 0014 | panic, `btree/iter.rs:452`, then a hang |
| E6, a journal entry that ends partway through an element | 0015 | panic, `journal/validate.rs:318` |
| E7, the entry replayed for want of a flush is not validated | 0016 | assertion, `alloc/accounting_mem.rs:531`; seen in the engine's test only, with the app's options the open ended in an error |
| E8, damaged btree roots | 0014, 0017 to 0019 | panics, `btree/cache/state.rs:166`, `btree/interior/root.rs:251`, `btree/read.rs:1005`; some lost roots not recorded |
| E9, a child pointer that names another cached node | 0020 | a walk that never ends, or a panic, `btree/iter.rs:694`; now an error |
| E15, a half-written newest journal flush | 0021 | the disk is refused, `fsck_errors_not_fixed` (G38) |

- **A damaged snapshots root refuses the whole image** with patch 0017 (winbcachefs' 0010), also when
  the filesystem has no snapshots; winbcachefs could read such an image before. With the app's
  options the one tried here was refused before the patch too (`fsck_errors_not_fixed`).
- **Patch 0018 newly refuses** a root of alloc, lru, freespace and others whose seq is in the last 256 values;
  before, the image opened and failed only at close (42 crafted cases in the review).
- **`norecovery` (2026-12-23, plan-damage D1) keeps our open out of the reach of E10 and E12 to E14:** on the images of the
  shared list E10 opens and says damaged, E12 and E13 end (7 of 7 did not before), E14's 8 opens ended.
- **A panic in the engine, E10, not from the patches** (review of 2026-12-22): a root whose btree id was changed to an unused
  one below 63 (seen with 40 and 62) panics in `fs/btree/check_topology.rs:600`, "a root, after
  topology_check_root()". One flipped bit is enough if the checksum is made again or absent. 152 of 3,816 damaged
  copies, all of this kind; no fix yet. Image: `/var/tmp/abfs/findings/CRASH-smoke-clean_root17_id40.img`.
- **A lost root nobody records, not from the patches:** the dirents root of a clean image relabelled as another
  btree (E11): the disk opens as an empty folder, exit 0, nothing in the log. `btree_lost_data` cannot see it (E3).
  Image: `/var/tmp/abfs/findings/SILENT-smoke-clean_root2_id_1.img`.
- The 12 tests of these patches run in a gate since 2026-12-22, `scripts/engine-tests.sh` ([works](works.md#engine)),
  with the 17 of the block source (patches 0006 and 0007), on the host only. The hosted step has not run yet: it does after the owner's next push.
- **The gate does not notice when the fix of patch 0011 (E1) is undone:** 0011 brings no test, and
  `unclean_image_opens` (0014), which replays a journal, passed without the fixes too. The patches are not changed for it:
  they match winbcachefs'.

## G38: a read of a damaged disk succeeds with wrong answers (E3)
- **Status:** detected, and since 2026-12-23 a file that cannot be trusted does not open (plan-damage D2); a folder that misses
  entries is marked, and no text tells the user of either (D4, D5). The engine still drops damaged keys, or uses
  a node with a wrong checksum when there is no other copy, and answers with success: files are missing
  or full of zeroes. What the app does with it ([decision](agents/decisions.md), 2026-12-22: by default the
  read fails) is not built; until then it is one warning in the log.
- **What is known** (`tools/fs-read/src/damage.rs`, `api::damage`; sticky until the volume closes,
  looked at after the open and after every call). `Damage::state()` is one of three, and from *unread* on an
  answer that came with success may be wrong:
  - *nothing met*;
  - *unread*: a read of the device failed, noted at the block source, and nothing says damage. The disk may be
    sound (a cable, an unplugged stick) or have a bad sector; what the engine then lacks it leaves out or reads as
    zeroes. Also when only one file's data could not be read, whose call failed itself: the state does not tell;
  - *damaged*: recorded on the disk (the superblock, as read before the open, has an error flag or names a btree
    that lost data), or found while reading (an error counted since the open, a btree marked lost, an error flag). The engine counts every failed check of a node, so the sign stays when the node leaves the
    cache. After a failed read only the kinds that bytes which did arrive can cause are damage (a list, decided
    for each of the 448 kinds of this pin).
- **One file or folder** (`tools/fs-read/src/trust.rs`: `Volume::doubt`, `Volume::doubt_of_entry`; `api::doubt`, for a file or
  folder without opening it): *damaged*, *unverified*, *unread*, or none. `api::open` refuses the three as `Damaged`,
  `Unverified`, `Unread`, before a handle exists. Which nodes count: [choices](agents/choices.md), 2026-12-23.
  - **Held back though right:** one marked node holds back every file it leads to, on a small disk all of them.
  - **A symlink listed as a folder is a way to it:** its entry, inode, text and what it passes are judged for every file below
    that folder, whichever name the app came by. Until the review of D2 they were not, and one flipped bit gave out
    another folder's file.
  - **A folder that misses entries:** an entry whose row fails, or a symlink with a lost target, is left out, logged, and
    `api::doubt` of the folder says so; the files listed beside it open. The mark is that of the last listing, so
    before one it says nothing. A lost target text is noticed: it is shorter than the size.
  - **A size change that its writer did not finish** (`norecovery` does not finish it): a half-moved insert or collapse of a range
    is *damaged*; a truncate opens, its data past the new end left alone.
  - **An open file is judged again** when the engine met an error since, before the bytes of that read are given out.
  - **An entry that leads to another file** is noticed also under a checksum that fits, when the file remembers another
    name (`bi_dir`, `bi_dir_offset`); not if it remembers none.
  - **Cost**, on the PC, at each open and not kept: a 1 GiB file in
    64k extents 10 to 11 ms, with 262,144 extents 147 ms (the review measured 12 to 21 and 159 to 252 ms); a small file about
    15 microseconds, each of its entries about as much. Not measured on the tablet.
  - **Not noticed for a file, each under a node checksum that fits:** another extent of the same size showing through (an
    overwrite lost after a snapshot), or a key of its extents or of shared data that leads to other data with a checksum
    that fits it; a longer size (the rest reads as zeroes, as in a sparse file), or a shorter one within the last block; in
    a case-insensitive folder, a name with a letter's case changed; data the kernel driver keeps inside the extents key, if that key
    is lost, where the count of sectors agrees. Also: data without checksums, and an id opened before any folder listed it,
    judged without a folder entry.
  - **Not noticed for a folder, the same way:** an entry lost or renamed; a size or date in a row; a snapshot or subvolume in it, when its own key is
    gone or changed: the engine leaves such an entry out of a listing, as it does for good reasons too.
- **The rule holds in the test:** an answer, a listing or a piece of a file, is judged when it is given: if it is
  wrong, the damage, or on a sound disk the failed read, is known by then ([works](works.md#host-smoke-test)).
- **Not detected, and wrong:** damage under a node checksum that fits. It is what the disk says, so only
  keys that make no sense are noticed. The test makes the checksum again after a flip, prints each silent wrong
  answer and fails if it falls under none of four named limits: a name lost or changed, a size or date in a row, a longer
  size or one shorter within the last block, an extent key that leads to other data. Silent ones, 3 of 60 on one image and 4 of 60 on another: a row of
  `/nested/level1/level2/` changed (dirents, byte 1510 of the node, bit 1); one of the 8 rows of the
  root folder missing (dirents, byte 1265, bit 5; the second image only); `/large-5m.bin` with wrong
  bytes (extents, byte 1786 bit 7, and byte 1752 bit 3). A plain flip on a disk does not do this; a
  fault in the writer's memory can.
- **Not detected without metadata checksums** (`--metadata_checksum=none`, not the default): a plain flip can do the
  same. 1 of 104 flips was silent: `/large-5m.bin` wrong, bit 0 of byte 1525 of an extents node.
- **Not detected, engine bugs of the shared list** (G37): E11, a btree root relabelled as another
  btree: the engine records nothing. For the four btrees that are never empty (dirents, inodes, subvolumes, snapshots) the
  reader notices it since 2026-12-23 and says damaged; a lost extents root shows in each file's sector count. E10, a
  root relabelled as an unused btree, opens since `norecovery` and says damaged.
- **An engine bug found on the way, avoided in the reader, not fixed in the engine and not in the shared list yet:** on a disk
  not shut down whose files have a snapshot, `inode::find_by_inum` can give an inode as it was before: wrong size, dates and
  link count, with success. It goes through the key cache; the fill (`btree/key_cache/fill.rs`, `btree_key_cache_fill`)
  drops `WITH_JOURNAL` and looks in the journal only for a key of the very snapshot asked for, so a newer key of the snapshot
  above is missed as long as the journal is not replayed, and with `norecovery` it never is. A file cut to 1 MiB before
  the snapshot came out whole, in its old size. `tools/fs-read` looks inodes up past the key cache (`find_inode`). Other
  callers in the engine still use the cached lookup; whether one matters to our reads was not looked at.
- **Opened with `norecovery` since 2026-12-23** (plan-damage D1): the recovery passes no longer repair in memory, and hide,
  what is damaged. Sound disks, older formats and unclean ones answer as before ([works](works.md#host-smoke-test)).
- **An unplugged stick whose newest journal flush is half written opens since engine patch 0021** (2026-12-23), whatever the
  size of its journal, with the answers of the disk without that flush ([works](works.md#host-smoke-test)). The
  engine took `last_seq` from the torn entry and dropped the older ones that the flush before it needs (E15, `entry_add()`).
  - **`read_entire_journal` stays, for another state** (unclean, journals up to 64 MiB): a disk marked unclean whose superblock
    lists no journal. The engine then reads no journal, finds no roots and refuses it. One image has that state, made by clearing the
    clean bit by hand (winbcachefs' `clean-bit-cleared`). In the code read here (this pin, and the C of 2026-06) a writer
    ties the two together, so it leaves no such disk; older writers were not looked at. With a journal over 64 MiB it is refused.
  - A journal in which no flush has a good checksum is now kept in memory whole, up to 1/128 of the device: not measured.
- **Not known to the state:**
  - damage in what was not read yet: no state means "nothing met", never "healthy";
  - what the engine finds only while it closes the filesystem (it is in the engine's log);
  - a damaged journal entry: the engine adds it to the device's checksum counter, as it does for the
    torn entry of a normal unplug, so that counter is not used;
  - a superblock read from its backup copy;
  - an error of a kind the superblock tells the engine to be silent about (`errors_silent`, set by some version
    changes) is not counted. The btree is still marked lost when the engine drops a key from a node, so that damage is
    known: with every kind silenced, 280 flips under a fitting checksum gave the same 15 silent wrong answers
    as without.
  - with an image opened by its path (`open_engine_path`, tools only), a failed read of a journal bucket's header,
    which the engine swallows without counting it (`journal/read.rs`, `peek_bucket`). The app opens block sources.
- **"Found" can also be an inconsistency that harmed no answer here:** in the test many cases have the
  damage known and every answer right.
- **Not tested:** the kinds of damage G14 lists, and a filesystem over several devices (G32).
