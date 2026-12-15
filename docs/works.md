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

## Syscalls inside an Android app

From [probes/seccomp.md](probes/seccomp.md): Lenovo TB336FU, Android 16 (API 36), kernel 5.15 GKI,
2026-12-14, one device. Command: `scripts/seccomp-probe-app.sh` (the tablet over adb, see
[decisions](agents/decisions.md) for the adb set-up).

| Works in an app | Killed by SIGSYS in an app |
|---|---|
| membarrier (QUERY, REGISTER_PRIVATE_EXPEDITED, PRIVATE_EXPEDITED), futex, preadv2, pwritev2 (also RWF_SYNC), fallocate (also PUNCH_HOLE), sched_setaffinity, clone3, `openat(O_DIRECT)` and a write to that file on `/data` | io_uring_setup, io_uring_enter, io_uring_register, keyctl, add_key, request_key |

`scripts/seccomp-probe.sh` runs the same tests as the adb shell user, which has no seccomp filter:
there everything returns a result or an errno.
