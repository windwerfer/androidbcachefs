# What works

Proven facts only, each with the command that proves it, where it ran and when. A fact that has not
been run is a gap ([gaps](gaps.md)), not a line here. Remove a line when it stops being true.

## Engine

| Fact | Command | Where, when |
|---|---|---|
| The engine type-checks for Android (upstream 11c35f7 + `patches/`) | `scripts/android-check.sh` (exit 0) | dev container, 2026-12-15 |
| The engine type-checks for the host (x86_64), patched tree | `cd bcachefs-tools && cargo check --locked -p bcachefs-kernel` (exit 0) | dev container, 2026-12-14 and 2026-12-15 |
| The engine builds for Android and links as a shared library (API 29, `-z defs`) | by hand in session android-compile-1, not scripted | dev container, 2026-12-14 |
| The C libraries build for Android as static PIC libraries: liburcu 0.15.3, lz4 1.10.0, zstd 1.5.7 (zlib is the NDK's) | `scripts/android-deps.sh` (inside android-check.sh) | dev container, 2026-12-14 and 2026-12-15 |
| The clone is the pin plus the 3 patches (`apply-patches: bcachefs-tools already has the 3 patch(es) on 11c35f7...`) | `scripts/apply-patches.sh` | dev container, 2026-12-15 (inside android-check.sh) |

Compile only: the engine has not run on a phone yet.

## Host smoke test

Dev container (x86_64), 2026-12-15, at commit 1cde836: `scripts/host-smoke.sh` exited 0 twice in a
row from an empty `/var/tmp/abfs/images/` (logs `/var/tmp/abfs/logs/host-smoke-run{1,2}.log`).

| Fact | Proved by |
|---|---|
| A bcachefs image is made and filled without root, loop device or mount: `bcachefs format --source` on a 64 MiB file | `scripts/make-test-image.sh` (inside host-smoke.sh) |
| The engine opens the image `O_RDONLY` (`read_only` + `nochanges`), every descriptor on it checked in `/proc/self/fdinfo` | `tools/host-smoke` (`# image fd 3: read-only (flags 0o100000)`) |
| It lists every directory (root, `nested/level1/level2`, `lost+found`) and reads all 14 entries with the right type, size and sha256: 1 MiB and 5 MiB + 123 bytes of data, an empty file, a 4097-byte file, a non-ASCII UTF-8 name (`grüße-日本.txt`), a symlink's target | the manifest comparison in host-smoke.sh |
| The image's sha256 is the same before and after the read | host-smoke.sh |
| Hostile copies: truncated to 1 MiB and to half give a clean error (`device_size_too_small`); garbage over the primary superblock is read from the backup with the right tree; none crashes, hangs or is changed | host-smoke.sh |
| A wrong hash in the expected manifest makes it fail (exit 1, the line shown in the diff) | `scripts/host-smoke.sh --expect` with one changed hash, once (log `/var/tmp/abfs/logs/host-smoke-negative.log`) |

The image's own bytes differ from run to run (format is not byte-reproducible); its contents and
manifest do not. Not proved: the [block-source](contracts/block-source.md) trait (G10), anything on
Android, the syscalls the read path issues (G13).

## Syscalls inside an Android app

From [probes/seccomp.md](probes/seccomp.md): Lenovo TB336FU, Android 16 (API 36), kernel 5.15 GKI,
2026-12-14, one device. Command: `scripts/seccomp-probe-app.sh` (the tablet over adb, see
[decisions](agents/decisions.md) for the adb set-up).

| Works in an app | Killed by SIGSYS in an app |
|---|---|
| membarrier (QUERY, REGISTER_PRIVATE_EXPEDITED, PRIVATE_EXPEDITED), futex, preadv2, pwritev2 (also RWF_SYNC), fallocate (also PUNCH_HOLE), sched_setaffinity, clone3, `openat(O_DIRECT)` and a write to that file on `/data` | io_uring_setup, io_uring_enter, io_uring_register, keyctl, add_key, request_key |

`scripts/seccomp-probe.sh` runs the same tests as the adb shell user, which has no seccomp filter:
there everything returns a result or an errno.
