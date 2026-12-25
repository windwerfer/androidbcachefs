# Pitfalls

Things that broke, with cause and fix. Add one when something costs a session time; keep each short.

## A comment line starting with `# shellcheck` is a directive
- **Seen:** 2026-12-17 (a3cbdc2, `scripts/lib.sh`) and 2026-12-21, `scripts/ci.sh` at bedc9f4: lint failed with SC1073 "Couldn't parse this
  shellcheck directive" on `scripts/lint.sh` line 6, a rewrapped prose comment.
- **Cause:** shellcheck reads any comment line whose first word is `shellcheck` as a directive.
- **Fix:** start such a line with another word ("The shellcheck binary ...", c.f. the lint.sh
  header); run shellcheck after the last edit to a script, not before it.

## Gradle refuses the runner's SDK beside ours
- **Seen:** 2026-12-20, hosted Build at 10cde70: `:app:compileDebugJavaWithJavac` failed with
  "Several environment variables and/or system properties contain different paths to the SDK"
  (`ANDROID_HOME` ours under `/var/tmp/abfs/toolchain/sdk`, `ANDROID_SDK_ROOT` the runner's).
- **Cause:** GitHub's Ubuntu images export `ANDROID_SDK_ROOT`; the Android Gradle plugin refuses
  two different SDK paths. The dev container sets neither, so it passed here.
- **Fix:** `scripts/android-toolchain.sh` unsets `ANDROID_SDK_ROOT` where it exports our
  `ANDROID_HOME` (session g9-ci-fix2); `scripts/android-build.sh` passed here with the runner's
  value exported.

## The encrypted image without a passphrase hangs on the hosted runner
- **Seen:** 2026-12-20, the first GitHub Actions run: host-smoke's `no-passphrase` case ended at
  the 300 s timeout (exit 124); in the dev container it failed at once with `no_encryption_key`.
- **Cause:** an open with no key asks for the passphrase. The runner runs systemd, so the question
  waits for somebody to answer; the container has no systemd, so the tool fails at once.
- **Fix:** `tools/fs-read` reads the superblock first and refuses an encrypted one with no
  passphrase (`no_encryption_key`) before the open (session g9-ci-fix); the engine is never left to
  prompt. host-smoke expects that refusal's words.

## Gradle's verification metadata, written on a warm cache, misses files
- **Seen:** 2026-12-20, the first hosted Build: a cold cache failed verification on four `.module`
  and `.pom` files of `classpath` (tools/android-smoke); a cold check found two more, one in
  tools/app's `:androidLintTool`.
- **Cause:** `--write-verification-metadata` records only what that run fetches or resolves;
  metadata files already in `GRADLE_USER_HOME` that the resolution did not touch again are left
  out, and a second project on the same home records nothing new.
- **Fix:** the six entries added to both projects, each checked against Maven Central
  (session g9-ci-fix). Write the metadata on an empty `GRADLE_USER_HOME`, one per project
  ([android-build](android-build.md)).

## A large usbfs bulk transfer fails with `ENOMEM`
- **Seen:** 2026-12-20, the owner's first `scripts/usb-smoke.sh` run on the TB336FU: the stick
  opened and the engine started, then `READ(10): data: ENOMEM`, a reset recovery that timed out,
  and every later read failed.
- **Cause:** usbfs's `USBDEVFS_BULK` refuses a buffer over `MAX_USBFS_BUFFER_SIZE`, 16384 bytes
  (`proc_bulk`, `drivers/usb/core/devio.c`); a read of usb-storage's 240 sectors is 120 KiB. The
  sim has no such cap, so the host tests passed.
- **Fix:** `Usbfs::bulk` moves a transfer in pieces of at most 16 KiB, one timeout for all
  (07ac701, choices 2026-12-20). A limit of the real kernel interface is checked against the
  kernel's source, not only the sim. Run on the tablet 2026-12-20: a whole walk of the stick
  passed ([probes/usb.md](probes/usb.md)).

## `cargo check` passes, the build fails: the engine's RCU auto traits
- **Seen:** 2026-12-18, session g10-s2: `cargo check` (host and Android) exit 0 with patch 0007,
  then `scripts/android-build.sh` failed, `NoDetach::<init::dev::Dev>::ERR`, "has something to
  detach before it's freed" (`fs/util/rcu.rs`).
- **Cause:** `FreeAnytime`, `DropAnytime`, `DropAtomic` and `NothingToDetach` are auto traits the
  engine's frees specialize on; a `dyn Trait` field lacks them unless the trait names them, and the
  `Detach` check is a const evaluated only at code generation, which `cargo check` skips.
  `BlockDevice` holds an `Arc<dyn BlockSource>` and every `Dev` holds a `BlockDevice`.
- **Fix:** `BlockSource` and `BlockRead` take the four as supertraits (patch 0007), as the
  engine's `StdioFile` does; a test asserts them for `BlockDevice`. A change to a type the engine
  frees is checked with `cargo build`, not only `cargo check`.

## Inside an app, io_uring and keyring syscalls kill the process (SIGSYS)
- **Seen:** 2026-12-14, seccomp probe on the Lenovo TB336FU, Android 16 ([seccomp](probes/seccomp.md)).
- **Cause:** the app's seccomp filter answers `io_uring_setup`, `io_uring_enter`,
  `io_uring_register`, `keyctl`, `add_key` and `request_key` with SIGSYS, not with an errno. The
  engine's fallbacks (synchronous IO, the passphrase) are reached only after the call that kills it.
- **Where:** `IoUring::new` runs at start-up, before any filesystem is opened:
  `os::shrinker::linux_shrinkers_init()` calls `blkdev::init()`. `request_key` is reached from
  `fs/data/checksum.rs` only when the superblock key is passphrase-encrypted and no key was passed.
  In the dev container `io_uring_setup` returns ENOSYS (its own seccomp filter), so the host runs
  the synchronous path the app takes.
- **Fix:** on Android, do not make those calls (decision 2026-12-15, gap G1): patch 0004,
  `blkdev::init()` returns before `IoUring::new` (synchronous IO, no ring, no completion thread);
  patch 0005, `keyring::request_key` returns ENOKEY without a syscall; the app passes keys
  directly. `revoke_key` keeps its keyring use: only the CLI's `bcachefs set-passphrase` calls it.
  Non-Android code is unchanged. Proved by the Android smoke test 2026-12-15. A SIGSYS handler is
  rejected.
- **Trap:** the adb shell user has no seccomp filter at all, so a test run with `adb shell` proves
  nothing about an app.

## A thread registered with RCU must not exit registered (SIGSEGV in `wait_for_readers`)
- **Seen:** 2026-12-15 (UTC), the second `scripts/android-smoke.sh` run on the tablet: the right
  manifest, then SIGSEGV (null pointer) in liburcu's `call_rcu_thread` ->
  `urcu_memb_synchronize_rcu` -> `wait_for_readers`, about a second later (gap G18).
- **Cause:** `linux_shrinkers_init()` registers its caller with RCU for the life of the process
  (`rcu_register_thread`). The app called it on a Kotlin thread that then ended, still registered;
  RCU's reader list kept that thread's freed TLS. The CLI and the host harness call it on `main`,
  which lives until the process ends, so they never see it.
- **Fix:** the native library runs all engine work on one thread of its own that never exits
  (`tools/android-smoke/rust`). A thread that ends must call `linux_thread_exit()` first, as
  upstream's `fusemount.rs` does for fuser's workers. The script now also fails when the app is
  gone a few seconds after its result.
- **Seen again:** 2026-12-21, session g5-fix-fs-read: fs-read's unit test binary (4e8684d's
  `a_device_without_a_superblock_is_refused_before_the_open` calls `init` on a test-harness
  thread) crashed with SIGSEGV in 19 of 60 runs once an unrelated test was added, 0 of 60 before.
  Fix: the test drops a guard that calls `linux_thread_exit()` (0 of 200 runs after).

## `adb exec-in` ends before the remote command finishes
- **Seen:** 2026-12-15 (UTC), the first `scripts/android-smoke.sh` run on the tablet (adb 37.0.3).
- **Cause:** `adb exec-in "run-as PKG sh -c 'cat > f.tmp && mv f.tmp f'" < file` closes the session
  at the end of stdin; the remote command is gone before `mv` runs (the 64 MiB image arrived as
  `smoke.img.tmp`; three bytes arrived as an empty file).
- **Fix:** `adb shell -T "..." < file`: the shell protocol (v2) without a pty passes the bytes as
  they are and waits for the command after EOF. The script checks the sha256 on the tablet.

## bionic has `__errno`, not `__errno_location` (linux-keyutils)
- **Seen:** 2026-12-14, the first `cargo check` for `aarch64-linux-android`.
- **Cause:** linux-keyutils reads errno through `libc::__errno_location()`, which is glibc's
  and musl's name; bionic's is `libc::__errno()`. So in 0.2.5 and 0.2.6 (2026-11-30) and main.
- **Fix:** a copy in `third_party/linux-keyutils` with a `cfg(target_os = "android")` choice in
  `src/errors.rs`, used through patch 0001 (`[patch.crates-io]`). See
  `third_party/linux-keyutils/PROVENANCE` and gap G2.

## `SocketAddrExt` is under `std::os::android` on Android (plymouth.rs)
- **Seen:** 2026-12-14, same check.
- **Cause:** `fs/util/plymouth.rs` imports `std::os::linux::net::SocketAddrExt`; on Android std
  has the same trait as `std::os::android::net::SocketAddrExt`.
- **Fix:** patch 0002, a `cfg` on the import.

## `/workspaces` is owned by root
- **Seen:** 2026-12-14, setting up the repo.
- **Cause:** the container's `/workspaces` is root-owned and sessions never use sudo.
- **Fix:** nothing is written directly into `/workspaces`; the repository is in
  `/workspaces/bcachefs/`, which the container's user owns.

## android-check.sh takes about 5 minutes cold
- **Seen:** 2026-12-15.
- **Cause:** it builds the C libraries if their version changed, rebuilds the clone from the pin and
  `patches/`, and type-checks the whole engine for Android.
- **Fix:** run it in the background with a log, for example
  `scripts/android-check.sh > /var/tmp/abfs/logs/android-check.log 2>&1`, and wait for it; do not
  rerun it because it is slow.

## The bcachefs-tools clone does not build on its own
- **Cause:** patch 0001 points `[patch.crates-io]` at `../third_party/linux-keyutils`.
- **Fix:** build only inside this repo, after `scripts/apply-patches.sh`.

## An open that writes nothing takes two options
- **Seen:** 2026-12-15, reading `fs/sb/io.rs` for the host smoke test.
- **Cause:** `read_only` is about the filesystem; the device is opened without write access with `nochanges`.
- **Fix:** open with `read_only` and `nochanges` (as `tools/host-smoke` does); the harness checks
  `/proc/self/fdinfo` so a regression fails the test.

## A crate outside bcachefs-tools does not get its cargo set-up
- **Seen:** 2026-12-15, the first build of `tools/host-smoke`: `error[E0554]: #![feature] may not
  be used on the stable release channel` in `bcachefs-vstructs`.
- **Cause:** upstream allows unstable features per crate through `RUSTC_BOOTSTRAP` in
  `bcachefs-tools/.cargo/config.toml`, and puts its overrides in its `[patch.crates-io]`; neither
  reaches another workspace.
- **Fix:** `tools/Cargo.toml` repeats the overrides and the scripts set the same `RUSTC_BOOTSTRAP`
  (`ENGINE_RUSTC_BOOTSTRAP` in `scripts/lib.sh`) for their cargo calls; `scripts/tools-sync.sh`
  fails when they drift from upstream's (G10). Build the tools through the scripts.

## The first host smoke run builds for a long time
- **Seen:** 2026-12-15, cold target: the release CLI took 13 min 41 s, the harness 4 min 42 s;
  warm, the whole script ran in about 6 s.
- **Fix:** run it cold in the background with its log, as android-check.sh.

## An encrypted test image is made in three steps
- `scripts/make-test-image.sh --kind encrypted` formats with `--no_passphrase`, copies the tree, then sets the
  passphrase with `bcachefs set-passphrase` on the image file. Keep that order.

## The debug APK doubles in size after a rebuild
- **Seen:** 2026-12-20, g5-s9c-finish: `abfs-app-debug.apk` was 21076051 bytes after the library
  changed, though its entries add up to 10605747 bytes (`unzip -l`).
- **Cause:** the debug APK is packaged incrementally; the old library's bytes stay in the file as
  dead space. The content is right: `scripts/android-build.sh` compares the packed library with the
  one just built.
- **Fix:** none needed; it only costs install time over Wi-Fi. Deleting
  `/var/tmp/abfs/build/app/gradle/outputs/apk/debug/` before a build should give a compact file
  (not tried).

## Two opens of one image can differ in `/lost+found`
Compare two opens only on an image that was initialised, as `make-test-image.sh` makes them (seen 2026-12-22 on images that were not).

## `cargo fmt --all` in `tools/` reformats the engine
- **Seen:** 2026-12-23: 581 `.rs` files of `bcachefs-tools/` changed by
  `cargo fmt --manifest-path tools/Cargo.toml --all`, run twice by a worker.
- **Cause:** `--all` also formats path dependencies, and `bcachefs-kernel` is one.
- **Fix:** name our crates, `cargo fmt -p abfs-fs-read -p abfs-app`, or give `rustfmt` the files; then
  `git -C bcachefs-tools status --short` must be empty. Undone with `git -C bcachefs-tools restore .` once a copy
  of its HEAD, formatted the same way (twice: one file changed again on the second pass), was equal in all files.

## A damaged node in the encrypted test image that was not damaged
- **Seen:** 2026-12-24: the damage test read a file of `clear-key.img` that should have been refused.
- **Cause:** the test looked for the nodes of a btree by the header of each node. In an encrypted filesystem that part of the header is
  encrypted, so it found none and damaged nothing. An older check went over the same empty list and passed.
- **Fix:** `of_btree` in `tools/app/rust/tests/damage.rs` takes the root's place from the superblock, and a mark that is not met fails.

## A test image that could not be made
If `scripts/host-smoke.sh` stops while it makes an image, keep the log, report it and run it again: our reader had not begun.
One such failure alone is no reason to change the test.

## A key taken out of an image was the only one of its set
- **Seen:** 2026-12-25, host-smoke at ca54a2b on a cloud computer: the damage test held 11 good files back as unverified.
- **Cause:** the test takes one extent out of a btree node and makes the checksum right. In that image, new for each run, it was the only
  key of its set, and the engine reports an empty set as damage, as it should.
- **Fix:** `extent_gone` in `tools/app/rust/tests/nodes/mod.rs` leaves such an extent alone.
