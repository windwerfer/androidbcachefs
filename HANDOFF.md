# HANDOFF: seccomp probe on the tablet (2026-12-14)

Brief: `prompts/seccomp-probe-1.md` (gap G1). Finished; all five steps done. Results: `docs/probes/seccomp.md`.

## Done
- `tools/seccomp-probe/probe.c`, `scripts/seccomp-probe.sh`: run as the shell user, which has no seccomp filter at all.
- `tools/seccomp-probe/app/`, `scripts/seccomp-probe-app.sh`: the same tests in an app (no Java code, targetSdk 36).

## State
- In an app, all io_uring syscalls and `keyctl`, `add_key`, `request_key` kill the process with SIGSYS. No errno, so the
  engine's fallbacks to synchronous IO and to the passphrase are never reached.
- membarrier, futex, preadv2, pwritev2, fallocate, sched_setaffinity, clone3 and O_DIRECT work in an app.
- The probe is removed from the tablet. The engine is unchanged, and still has not run on a device. Nothing is pushed.

## Next step
A patch to the engine for `target_os = "android"`: `init()` in `os/linux_user/blkdev.rs` takes synchronous IO without
calling `IoUring::new()`, and `request_key()` in `os/linux_user/keyring.rs` returns ENOKEY without calling `keyctl`
(also look at `revoke_key()` in `fs/data/checksum.rs`). Then the open items below.

---

# Earlier: repo skeleton and first Android compile (2026-12-14)

Brief: `prompts/android-compile-1.md`. Stopped by the usage limit before the documents were written.

## State
The engine crate (`bcachefs-kernel`, upstream 11c35f7 + 3 patches) type-checks and builds for
`aarch64-linux-android` (API 29). Compile only: nothing has been run on a phone or an emulator.

Done (brief items 2 to 6, and part of 1):
- `.gitignore`, `LICENSE`, `UPSTREAM`, `rust-toolchain.toml` (1.100.0, as winbcachefs).
- `scripts/apply-patches.sh`, `export-patches.sh`, `lib.sh`: the clone, and a check that it equals pin + `patches/`.
- `scripts/android-deps.sh`, `android-env.sh`: liburcu 0.15.3, lz4 1.10.0, zstd 1.5.7 as static PIC libraries
  in `/var/tmp/abfs/sysroot`; zlib is the NDK's, with a `.pc` of ours.
- `third_party/linux-keyutils`: 0.2.5 with bionic's errno.
- `patches/`: 0001 use that copy, 0002 plymouth's `SocketAddrExt`, 0003 no `pwritev2()` on Android.
- `scripts/android-check.sh`: the gate script.

Open:
- Item 1: `README.md`, `CLAUDE.md`/`AGENTS.md`, `docs/agents/devlog.md` do not exist yet.
- Item 7: `docs/findings.md` does not exist yet.

## Gates
| Gate | Result |
|---|---|
| `cargo check --target aarch64-linux-android -p bcachefs-kernel` | exit 0, run by hand |
| `scripts/android-check.sh` | **not run as a whole**; its three steps each passed separately, the check before the libraries were rebuilt as PIC and without `--locked` |
| Host `cargo check --locked -p bcachefs-kernel` (x86_64, patched tree) | exit 0 |

`cargo build` for Android and linking the crate as a shared library (API 29, `-z defs`) passed too.

## Decisions
- keyutils: a fixed copy (bionic's errno) through `[patch.crates-io]`; upstream still has the bug in 0.2.6 and main.
- `pwritev2()`: bionic has it from API 33 only; `submit_sync()` does an `fdatasync()` after a FUA write anyway.
- The static libraries are PIC: without it liburcu's thread-locals do not link into a shared library.

## Notes for docs/findings.md
Read in the code, not tested on a device:
- `os/linux_user/blkdev.rs`: `open_flags()` uses O_DIRECT unless BLK_OPEN_BUFFERED; sizes come from st_size for a file and
  BLKGETSIZE64 for a device; also BLKSSZGET and BLKROTATIONAL.
- io_uring, `keyctl` and the key lookup: see `docs/probes/seccomp.md`.
- sysfs/debugfs: the brief lists them as blockers, but `kobject.rs` and `debugfs.rs` in `os/linux_user` keep in-process
  trees of their own, not `/sys`. Other uses of `/sys`, `/proc` and `/dev` in `fs/` were not searched yet.
- CLI: `rsblkid` and `fuser` are dependencies of `bcachefs-tools`, not of the engine. The CLI check for Android was
  not run, so its errors are only known from the brief.

## Open from that session
Run `scripts/android-check.sh` as a whole and record the result. Then write `docs/findings.md` from the notes above (first
search `fs/` and `os/linux_user` for `/sys`, `/proc`, `/dev`), then `README.md` and `AGENTS.md`/`CLAUDE.md`. The brief puts the
devlog in `docs/agents/devlog.md`, the wrap-up request in `log/devlog.md`: pick one.
