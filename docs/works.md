# What works

Proven facts only, each with the command that proves it, where it ran and when. A fact that has not
been run is a gap ([gaps](gaps.md)), not a line here. Remove a line when it stops being true.

## Engine

| Fact | Command | Where, when |
|---|---|---|
| The engine type-checks for Android (upstream 11c35f7 + `patches/`, 5 patches with G1's 0004 and 0005, linux-keyutils 0.2.6) | `scripts/android-check.sh` (exit 0) | dev container, 2026-12-15, at 561fa29 |
| The NDK r27c zip (663 987 688 bytes, sha1 as in Google's SDK repository manifest) is fetched at a pinned sha256 and `/var/tmp/abfs/env.sh` written from it; its tree is identical (`diff -rq`) to the NDK set up by hand before; without env.sh, android-env.sh stops naming the script | `scripts/android-ndk.sh` (exit 0); `scripts/android-build.sh` without env.sh (exit 1, once) | dev container, 2026-12-17, at 3cc9cb5 plus B9 |
| The block-source layer of patch 0006 (`os/block_source/`): `check_range` at and around `u64::MAX`, `check_geometry`, the `errno()` table for every error kind, `Aligned` head, middle and tail reads and splitting at the transfer limit against a counting fake (the reads issued asserted), a bounce allocation failure as `Io(NoMemory)`: 13 tests pass (`bio::submit` is tested from `tools/host-smoke`, below) | `cd bcachefs-tools && cargo test --locked -p bcachefs-kernel block_source` (13 passed) | dev container, 2026-12-17, at the 0006 commit |
| Patch 0007's `open_source` against a fake source: a read open (with `BLK_OPEN_EXCL`) gives a device with no descriptor, capacity `size >> 9`, the source's block size, not rotational, device number 0, the source's name; `BLK_OPEN_WRITE` gets `EACCES`; a bad geometry `EINVAL`; `BlockDevice` and `dyn BlockSource` keep the engine's four RCU auto traits: 4 tests, 17 with 0006's | `cd bcachefs-tools && cargo test --locked -p bcachefs-kernel block_source` (17 passed) | dev container, 2026-12-18, at the 0007 commit |
| Patch 0008 (`DevSpec`, `read_super_dev`, `OpenFs::open_devs`/`claim_devs`): the engine and the CLI type-check unchanged; the 17 tests above pass with it | `cd bcachefs-tools && cargo check --locked -p bcachefs-kernel`, `cargo check --locked` (exit 0 each); `cargo test --locked -p bcachefs-kernel block_source` (17 passed) | dev container, 2026-12-18, at the 0008 commit |
| `tools/block-source`'s `FileSource`: any range read right; out of range `OutOfRange` (also at `u64::MAX`); a file that shrank after the open `Io(Short { done })`; a directory, `/dev/null` (looked at, not opened), an empty and a missing file refused; `identity()` the file's (dev, ino), also through `from_fd`; the engine's RCU auto traits hold: 9 tests | `cd tools && cargo test --locked` (16 passed: these 9 and the 7 below) | dev container, 2026-12-18, at 06f4e4e |
| The engine's `submit_bio` source branch, through a device from `open_source` on a counting source: a flush bio and an empty write with `REQ_PREFLUSH` (the engine's own form of flush, patch 0009) complete with no read; a write, an empty FUA write, a 4096-byte write with `REQ_PREFLUSH` and `REQ_FUA`, and a discard fail with no read; a read past the end or at `u64::MAX` sectors fails with no read; an empty read succeeds; the fault source's `Gone` is sticky: 7 tests | `cd tools && cargo test --locked` (`abfs-host-smoke`) | dev container, 2026-12-18, at 81e415b |
| `tools/block-source`'s USB codec (`src/usb/`, plan-goal5 S1): every CDB's bytes against the SBC/SPC layouts written out in the test (TEST UNIT READY, REQUEST SENSE, INQUIRY, READ CAPACITY(10) and (16), READ(10) and (16), READ(10) or (16) chosen at the 2^32 edge); no command has a write or medium-changing opcode (33 named) and every opcode off the allow-list is refused on decode; every command data-in or no data; CBW and CSW layouts, CBW decode refuses each bad field, CSW decode every length 0-31 and each bad signature, tag, status and residue; INQUIRY, capacity and sense parsing refuse short answers, zero, non-power-of-two and overflowing capacities, odd sense formats, with errors, no panic: 32 tests | `cd tools && RUSTC_BOOTSTRAP=bcachefs_kernel,bcachefs_errno,bcachefs_vstructs cargo test --locked` (`usb_`, 32 passed; 67 in the workspace) | dev container, 2026-12-19, at the S1 codec commit |
| `tools/block-source`'s USB disk (`UsbDisk<T>: BlockRead`, `Bot`, `Transport`, `descriptors.rs`; plan-goal5 S2) against `tools/usb-sim`, a BOT device in software: the init sequence (GET MAX LUN, INQUIRY, TEST UNIT READY, READ CAPACITY(10), (16) when (10) says 0xFFFFFFFF); every byte of an image through `Aligned` at 512 and 4096, reads split at 240 sectors of 512 bytes, only allow-listed opcodes sent; from a file; out-of-range reads refused before any IO; hostile INQUIRY and capacity answers, a block above the transfer limit, GET MAX LUN answers and failures; each row of 2.4: stall on data and on the CSW, bad signature, tag, phase error (reset recovery, one retry), short data and a residue lie, timeout, gone (sticky, nothing sent after), failed reset recovery (sticky `Io`), UNIT ATTENTION power-on and 0x28 (`Gone` once open), NOT READY then ready up to the named counts, MEDIUM ERROR; the sim refuses a WRITE(10) CBW until a reset; `find_bot` on hostile descriptors: 20 `usb-sim` tests, 10 `usb_descriptors` | `cd tools && RUSTC_BOOTSTRAP=bcachefs_kernel,bcachefs_errno,bcachefs_vstructs cargo test --locked` (97 passed in the workspace: block-source 51, usb-sim 20) | dev container, 2026-12-19, at bb4325b |
| `tools/block-source`'s usbfs transport (`src/usb/usbfs.rs`, plan-goal5 S4) builds for aarch64-linux-android inside the library; its ioctl numbers (`USBDEVFS_CONTROL`, `BULK`, `CLAIMINTERFACE`, `RELEASEINTERFACE`, `IOCTL`, `CLEAR_HALT`, `DISCONNECT`) and the sizes and field offsets of `usbdevfs_ctrltransfer`, `usbdevfs_bulktransfer` and `usbdevfs_ioctl` match the NDK r27c `linux/usbdevice_fs.h` (`_Static_assert`s compiled by the NDK's aarch64 compiler; a wrong one fails it); on the host: errno to transfer error, timeouts never 0 (usbfs waits forever on 0), the descriptors read from offset 0 whatever the caller's offset (left unmoved), a non-usbfs fd refused at the driver unbind with `ENOTTY`, no descriptors refused. Not run against a USB device: S5 | `scripts/android-build.sh` (`usbfs ioctls and structures match the NDK's linux/usbdevice_fs.h`, exit 0, log `/var/tmp/abfs/logs/android-build-g5-s4.log`); `cd tools && RUSTC_BOOTSTRAP=bcachefs_kernel,bcachefs_errno,bcachefs_vstructs cargo test --locked` (102 passed, 1 ignored: the NDK check; block-source 55) | dev container, 2026-12-19, at 3eb3975 plus the S4 code (committed unchanged as a941399) |
| `Usbfs`'s bulk transfers go as pieces of at most 16 KiB, usbfs's `MAX_USBFS_BUFFER_SIZE` (plan-goal5 S5 fix): 120 KiB (240 sectors) as seven 16 KiB pieces and one of 8 KiB; 0, 13, 31, 512 and 16384 bytes one piece each; a short piece ends the transfer with the bytes moved; a failed piece fails it with no piece after; all pieces share the one timeout, each given what is left, a spent budget a `Timeout` between pieces, a timeout beyond the clock no deadline: 5 tests of the piece logic against a fake clock. Not yet run against a device | `cd tools && RUSTC_BOOTSTRAP=bcachefs_kernel,bcachefs_errno,bcachefs_vstructs cargo test --locked` (110 passed, 1 ignored; `usb_usbfs_bulk_chunked_*` 5 passed; log `/var/tmp/abfs/logs/tools-test-g5-s5b.log`) | dev container, 2026-12-20, at 07ac701 |
| The engine type-checks for the host (x86_64), patched tree | `cd bcachefs-tools && cargo check --locked -p bcachefs-kernel` (exit 0) | dev container, 2026-12-14 and 2026-12-15 |
| The engine builds for Android and links as a shared library (API 29, `-z defs`) | by hand in session android-compile-1, not scripted | dev container, 2026-12-14 |
| The C libraries build for Android as static PIC libraries: liburcu 0.15.3, lz4 1.10.0, zstd 1.5.7 (zlib is the NDK's) | `scripts/android-deps.sh` (inside android-check.sh) | dev container, 2026-12-14 and 2026-12-15 |
| The pin is upstream 66f0d49 (2026-12-15, v1.40.2): the 9 patches apply from scratch (`apply-patches: 9 patch(es) applied on 66f0d49...`, on a copy of the tree); the engine type-checks for the host and Android, the block_source tests pass (17), tools/ tests pass (19) | `scripts/apply-patches.sh`; `cargo test --locked -p bcachefs-kernel block_source`; `cd tools && cargo test --locked`; `scripts/ci.sh` ("passed: 7 gates", log `/var/tmp/abfs/logs/ci-g9-pin-move.log`) | dev container, 2026-12-19, at 649362d |
| `tools/` builds the engine as upstream does: its 2 `[patch.crates-io]` entries and `RUSTC_BOOTSTRAP` are upstream's, and the 109 packages of the engine's tree both lockfiles resolve have the same versions and sources; a changed `RUSTC_BOOTSTRAP` or patch entry fails it | `scripts/tools-sync.sh` (exit 0; inside android-check.sh and host-smoke.sh; exit 1 with the bootstrap list cut, once) | dev container, 2026-12-16, at 0e4e6e3 plus the script; at 66f0d49 (entries funty and linux-keyutils, 109 packages): 2026-12-19, at 649362d |
| `third_party/linux-keyutils` is the 0.2.6 crate from crates.io (sha256 in PROVENANCE) with only bionic's errno changed in `src/errors.rs`; a further change there fails the check | `scripts/keyutils-check.sh` (exit 0; exit 1 with a changed line, once) | dev container, 2026-12-15 |

It runs in an app on one tablet: see [Android smoke test](#android-smoke-test).

## Android build

| Fact | Command | Where, when |
|---|---|---|
| The smoke-test app builds: the native library for aarch64-linux-android (`libabfs_android_smoke.so`, exporting `Java_org_androidbcachefs_smoke_Engine_readTree`, needing only libz, libdl and libc) and the debug APK with it, from the pinned toolchain ([android-build](android-build.md)) | the build steps of `scripts/android-smoke.sh` | dev container, 2026-12-15, at 6430b14 and 561fa29; again at d04a178; 2026-12-16 at 0182aec, without a device (log `/var/tmp/abfs/logs/fix1-android-build.log`) |
| The Gradle build resolves only the locked versions (2 lockfiles) and checks every file against `gradle/verification-metadata.xml` (204 components, sha256): one changed hash (kotlin-stdlib 2.5.0's jar) fails it with "Dependency verification failed" | `scripts/android-build.sh` (exit 0; exit 1 with the changed hash, once) | dev container, 2026-12-17, at f6bb0e1 plus B8 (logs `/var/tmp/abfs/logs/android-build-fix5-b8.log`, `android-build-fix5-b8-negative.log`) |
| Without Kotlin (owner decision 2026-12-17): the library exports `Java_org_androidbcachefs_smoke_SmokeActivity_runSmoke` and needs liblog, libz, libdl, libc; the APK (10 346 507 bytes) has no `kotlin/` entry and no Kotlin class in its dex files, and its `debugRuntimeClasspath` is empty; no `.kt` file in the repository | `scripts/android-build.sh` (exit 0; inside `scripts/ci.sh`, exit 0, 7 gates), `unzip -l` and `dexdump` on the APK, `scripts/licences.sh` | dev container, 2026-12-19, at a5d4fc3 (code f184b52; logs `/var/tmp/abfs/logs/ci-drop-kotlin.log`, `android-build-drop-kotlin.log`) |
| The same build without a device, the export checked with `llvm-nm` and the needed libraries with `llvm-readelf` (only libz, libdl, libc; an APK of 13 009 299 bytes) | `scripts/android-build.sh` (exit 0; also inside `scripts/ci.sh`) | dev container, 2026-12-16, at dc82f48 plus the script (log `/var/tmp/abfs/logs/android-build-fix3-b4.log`) |

## Android smoke test

Lenovo TB336FU (HA2A7MWP), Android 16 (API 36), ABI arm64-v8a, kernel 5.15.197-android13-8, build
`BP2A.250605.031.A3` (getprop, uname), over adb from the dev container. 2026-12-15 23:10 to 23:13
UTC, at commit d04a178: `scripts/android-smoke.sh` exited 0 twice in a row (logs
`/var/tmp/abfs/logs/android-smoke-run{3,4}.log`). One tablet, one Android version, one image.

| Fact | Proved by |
|---|---|
| A normal app (`org.androidbcachefs.smoke`, debug, no root) runs the engine with patches 0004 and 0005 and is not killed by the seccomp filter: no SIGSYS, nothing in the crash buffer, still alive 10 s after its result (gap G1) | android-smoke.sh |
| The engine opens the image file from the app's files directory (Kotlin opens it read-only, the engine reopens `/proc/self/fd/N`) and reads all 14 entries with the right type, size and sha256, the same manifest as on the host | the manifest comparison in android-smoke.sh |
| The image's sha256 on the tablet is the same before and after the read | android-smoke.sh |
| The app without Kotlin (one Java activity of 35 lines, 0 `.kt` files; `app-debug.apk` 10 346 507 bytes; `libabfs_android_smoke.so` exports `Java_org_androidbcachefs_smoke_SmokeActivity_runSmoke`, needs `liblog.so libz.so libdl.so libc.so`) reads the image through the block-source trait (`FileSource::from_fd`, G10 S4): all 14 entries match `smoke.manifest`, the image's sha256 (`695af1ba98d773fd14b36161ee9b835f8e6d4b24b7164f7fc9f04ad451b83157`) is unchanged, the app is uninstalled with its image and results | android-smoke.sh exit 0, tablet `HA2A7MWP` (Lenovo TB336FU, Android 16, API 36, arm64-v8a), 2026-12-19 06:25:22Z, at ccaa4a1 (log `/var/tmp/abfs/logs/android-smoke-s4-nokotlin.log`) |
| A wrong hash in the expected manifest makes it fail (exit 1, the line shown in the diff) | `scripts/android-smoke.sh --expect` with one changed hash, once (log `/var/tmp/abfs/logs/android-smoke-negative.log`) |

Not proved on Android: hostile images, encrypted images (the keyring path of 0005 is not reached
by an unencrypted image), USB block devices (goal 5), API 29 to 35.

## Host smoke test

Dev container (x86_64), 2026-12-15, at commit 1cde836: `scripts/host-smoke.sh` exited 0 twice in a
row from an empty `/var/tmp/abfs/images/` (logs `/var/tmp/abfs/logs/host-smoke-run{1,2}.log`).
Again exit 0 at b93e34a (linux-keyutils 0.2.6) and at 561fa29 (the walk moved to
`tools/smoke-walk`; the harness's listing compared byte for byte with the old one on one image).
Again exit 0 on the pin 66f0d49, at 649362d inside `scripts/ci.sh` (2026-12-19, log
`/var/tmp/abfs/logs/ci/host-smoke.log`): every image kind matched its manifest, images unchanged.

| Fact | Proved by |
|---|---|
| A bcachefs image is made and filled without root, loop device or mount: `bcachefs format --source` on a 64 MiB file | `scripts/make-test-image.sh` (inside host-smoke.sh) |
| The engine opens the image `O_RDONLY` (`read_only` + `nochanges`), every descriptor on it checked in `/proc/self/fdinfo` | `tools/host-smoke --by-path` (`# image fd 3: read-only (flags 0o100000)`) |
| Every image kind (smoke, compressed, many, encrypted), the wrong and missing passphrase, the hostile copies and trees are read through the block-source trait (`FileSource`, its one descriptor `O_RDONLY \| O_CLOEXEC`, flags `0o2100000`), with the same results and the same named errors as by path; the manifests by source and by path are byte for byte the same; no bio but reads reached the source; the engine's `io_done` write counter is 0 after each walk | host-smoke.sh (`the manifest by source is the manifest by path`), dev container, 2026-12-18, at 6be6635 plus the smoke commit (log `/var/tmp/abfs/logs/host-smoke-g10-s3.run`) |
| A source gone mid-walk (the fault source gone at read 63 of the 127 a walk of the smoke image takes) ends in a clean error (exit 1, `data_read_io_err`), no panic; gone at reads 0, 1, 5, 20, 100 and 126 too, once by hand: `BLK_STS_IOERR` reading the superblock, `EINVAL_node_scan_no_nodes` at the open, `data_read_io_err` in the walk | host-smoke.sh (`fault: ok`); the other points by hand, dev container, 2026-12-18 |
| The logical block size differs and does not matter: the smoke image's filesystem block is 512 bytes; by path the engine sees the file's `st_blksize` (4096), retries the superblock read buffered and ends with `nodirect_io`; through `FileSource` (512 bytes) it does not retry (`nochanges,read_only`); both read the same manifest | host-smoke.sh (`read: engine with options`), dev container, 2026-12-18 |
| It lists every directory (root, `nested/level1/level2`, `lost+found`) and reads all 14 entries with the right type, size and sha256: 1 MiB and 5 MiB + 123 bytes of data, an empty file, a 4097-byte file, a non-ASCII UTF-8 name (`grüße-日本.txt`), a symlink's target | the manifest comparison in host-smoke.sh |
| Every image kind (smoke, compressed, many, encrypted with its passphrase, usb-stick) read as a USB stick: `tools/usb-sim` serving the image file read-only, `Aligned<UsbDisk<UsbSim>>` the engine's source, at 512- and 4096-byte blocks; every manifest matches, the Rust one the Python one, the smoke image's by USB byte for byte its `FileSource` one; the device saw only opcodes 0x00, 0x12, 0x25, 0x28 (plus 0x03 in the recovery walk) and refused no CBW (smoke 130 commands at 512, 140 at 4096; many 10 214; usb-stick 2324); at 4096 the engine retries the superblock buffered and ends with `nodirect_io`, as by path | host-smoke.sh (`-usb-512`, `-usb-4096`, `commands within the allow-list`), dev container, 2026-12-19, at 153e561 plus the S3 changes (committed unchanged as 4fa993d, f052d03; log `/var/tmp/abfs/logs/host-smoke-g5-s3.log`) |
| `tools/fs-read`'s `Volume` (plan-goal5 S6) on the smoke image through a `FileSource` and through `Aligned<UsbDisk<UsbSim>>` at 512 and 4096: label `abfs-smoke` and UUID 8a3c1e52-... as format set them; every one of the 14 entries against the tree the image was made from: `read_dir` names (sorted), kind, size, mode and mtime to the nanosecond (files and symlinks; the engine's `time_to_timespec`), each file read whole by `read_at` in pieces of 4099 and 1 MiB + 3 bytes (files up to 8 KiB also a byte at a time) and at offsets around its end (0 bytes at and past it, also at `u64::MAX`), each symlink's target; `read_dir`, `read_at`, `read_link` refused on the wrong kind of inode; a missing inode an engine error; 0 sectors written; no CBW refused. The read planning (`pieces`) and the open's refusals: 7 unit tests. Smoke-walk's walk is built on it: every manifest above unchanged | host-smoke.sh (`fs-read: file: ok: 14 entries`, `usb-512`, `usb-4096`; log `/var/tmp/abfs/logs/host-smoke-g5-s6.log`); `cd tools && RUSTC_BOOTSTRAP=bcachefs_kernel,bcachefs_errno,bcachefs_vstructs cargo test --locked` (fs-read 7 passed; log `/var/tmp/abfs/logs/tools-test-g5-s6.log`), dev container, 2026-12-20, at 0ffbbf5 plus the S6 changes |
| The smoke walk through the stick's faults (`--usb-recover`: CSW stalls once and twice, bad signature, bad tag, phase error, timeout, unit attention 0x29 on READ(10)s 3-21) matches its manifest; the log shows 5 reset recoveries, 12 cleared halts, REQUEST SENSE; every scheduled fault fired. The stick unplugged at READ 63 of 127 ends in a clean error (exit 1, `data_read_io_err`), no panic | host-smoke.sh (`smoke-usb-recover: ok`, `usb-gone: ok`), same run |
| A zstd-compressed image (`make-test-image.sh --kind compressed`: the smoke tree plus 4 MiB of text, 3 MiB of zeroes and a mixed file; 24 extents zstd-compressed per `bcachefs list`) is read with all 18 entries right, both manifests equal, the image unchanged | host-smoke.sh (`compressed: ok`), dev container, 2026-12-17, at a3bbd4b plus B10 (log `/var/tmp/abfs/logs/host-smoke-fix5-b10.log`) |
| An encrypted image (`--kind encrypted`: chacha20/poly1305, a passphrase set by `bcachefs set-passphrase`) is read with all 14 entries right, unlocked by the key derived from the passphrase and handed to the engine's open (no keyring); hello.txt's text is not in the image in the clear (it is in the unencrypted one); a wrong passphrase gives `EINVAL_incorrect_encryption_key`, none `no_encryption_key` (exit 1 each) | host-smoke.sh (`encrypted: ok`, `wrong-passphrase`, `no-passphrase`), dev container, 2026-12-17, at 1e51fe9 plus B10 (log `/var/tmp/abfs/logs/host-smoke-fix5-b10-enc.log`) |
| An image with 10 000 files in one directory (`--kind many`, its dirents over 14 btree nodes per `bcachefs list`) is read with all 10 015 entries right | host-smoke.sh (`many: ok`), dev container, 2026-12-17, at 9037aaf plus B10 (log `/var/tmp/abfs/logs/host-smoke-fix5-b10-many.log`) |
| The manifest the walk itself writes (`tools/smoke-walk`'s `Manifest`, the code the Android library returns) is byte for byte the Python manifest of the copied tree | host-smoke.sh (`ok: the Rust manifest is the Python manifest`), dev container, 2026-12-16, at f87105f plus B7 (log `/var/tmp/abfs/logs/host-smoke-fix4-b7.log`); android-build.sh exit 0 with it |
| The image's sha256 is the same before and after the read | host-smoke.sh |
| Hostile copies: truncated to 1 MiB and to half give a clean error (`device_size_too_small`); garbage over the primary superblock is read from the backup with the right tree; none crashes, hangs or is changed | host-smoke.sh |
| Hostile trees, each in an image of its own, give a named error (exit 1), not a crash: a 1 PiB sparse file is refused before any read as over the harness's byte budget (`--max-bytes`, default 64 GiB; the read path itself has no size limit); a dirent edited to point back at its grandparent is refused as a directory met twice (before fix-1: the walk recursed until the host copy's mkdir failed with ENAMETOOLONG) | host-smoke.sh, dev container, 2026-12-16 at 2f5992e (log `/var/tmp/abfs/logs/host-smoke-fix2.log`) |
| A file is read as a stream through one 1 MiB buffer (since S6 two: fs-read's and the walk's; not measured again): peak RSS of `abfs-host-smoke` was 19 744 KiB reading and copying a 1 GiB sparse file and a 300 000 000-byte random file (both copies byte-identical to the source), and 19 732 KiB on an image holding one 6-byte file | once, dev container, 2026-12-16, with the code of 2f5992e: two 1 GiB images made by `bcachefs format --source`, the harness run on each from `python3` reading `resource.getrusage(RUSAGE_CHILDREN).ru_maxrss`; not a gate |
| A wrong hash in the expected manifest makes it fail (exit 1, the line shown in the diff) | `scripts/host-smoke.sh --expect` with one changed hash, once (log `/var/tmp/abfs/logs/host-smoke-negative.log`) |

The image's own bytes differ from run to run (format is not byte-reproducible); its contents and
manifest do not. Not proved: the syscalls the read path issues (G13). Android: see [Android smoke test](#android-smoke-test).

## Lint

| Fact | Command | Where, when |
|---|---|---|
| The `tools/` workspace is `cargo fmt` clean and (every target) has no clippy warning, and `scripts/*.sh` (21 scripts) have no shellcheck finding (shellcheck 0.10.0, clippy 0.1.100, rustfmt 1.11.0) | `scripts/lint.sh` (exit 0; inside `scripts/ci.sh`) | dev container, 2026-12-19, at 0c676ad (log `/var/tmp/abfs/logs/ci-goal4-fix-i.log`) |

## Upstream canary

| Fact | Command | Where, when |
|---|---|---|
| The canary fetches upstream's HEAD into a scratch copy and names the first patch that does not apply: at 66f0d49 (2026-12-15) patch 0001 conflicts in `Cargo.toml` (exit 1, the warning) | `scripts/upstream-canary.sh` (log `/var/tmp/abfs/logs/upstream-canary-fix3.log`) | dev container, 2026-12-16 21:18 UTC, at 4e07444 plus the script |
| The canary end to end: upstream HEAD 66f0d49 (2026-12-15), 0 commits after the pin; all 9 patches apply, the re-export differs in 0 files, `tools/Cargo.lock` unchanged; tools-sync, android-check and host-smoke pass in the scratch copy (exit 0, "ok: upstream 66f0d49 takes the series, builds and reads the image") | `scripts/upstream-canary.sh` (log `/var/tmp/abfs/logs/upstream-canary-pre-goal5.log`) | dev container, 2026-12-19 17:05 to 17:27 UTC, at e30c4b3 |

Upstream had not moved past the pin, so this run proves the canary's steps, not the series on a
newer upstream. Not proved: a scheduled canary; it runs when a session runs it.

## CI

| Fact | Command | Where, when |
|---|---|---|
| The local CI runner runs the 7 gates of [AGENTS.md](../AGENTS.md#3-gates) that need no device and stops at the first failure: "passed: 7 gates" | `scripts/ci.sh` (exit 0, log `/var/tmp/abfs/logs/ci-goal4-fix-e.log`) | dev container, 2026-12-19, at d76d41d |

Hosted CI (GitHub Actions) comes once the repository is pushed (owner decision 2026-12-16, "CI
runner: a local script first"); not built.

## Syscalls inside an Android app

From [probes/seccomp.md](probes/seccomp.md): Lenovo TB336FU, Android 16 (API 36), kernel 5.15 GKI,
2026-12-14, one device. Command: `scripts/seccomp-probe-app.sh` (the tablet over adb, see
[decisions](agents/decisions.md) for the adb set-up).

| Works in an app | Killed by SIGSYS in an app |
|---|---|
| membarrier (QUERY, REGISTER_PRIVATE_EXPEDITED, PRIVATE_EXPEDITED), futex, preadv2, pwritev2 (also RWF_SYNC), fallocate (also PUNCH_HOLE), sched_setaffinity, clone3, `openat(O_DIRECT)` and a write to that file on `/data` | io_uring_setup, io_uring_enter, io_uring_register, keyctl, add_key, request_key |

`scripts/seccomp-probe.sh` runs the same tests as the adb shell user, which has no seccomp filter:
there everything returns a result or an errno.
