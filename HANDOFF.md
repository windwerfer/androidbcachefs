# HANDOFF: repo skeleton and first Android compile (2026-12-14)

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
| `git status` clean | yes, after this commit |

Beyond the brief: `cargo build` for Android passed, and so did linking the crate as a shared library with
`-C link-dead-code=yes -Wl,-z,defs` against API 29, so no C function is missing there. It needs only
libz, libdl and libc.

## Decisions
- keyutils: a fixed copy through `[patch.crates-io]`, not a cfg that makes it optional. The bug is the crate's, the fix
  is small and can go to its upstream, and the engine's code stays as it is. 0.2.6 and its main branch
  still have the bug. The licence files come from the crate's repository (main), as the 0.2.5 package has none.
- `pwritev2()`: bionic has it from API 33 only. `submit_sync()` already does an `fdatasync()` after a FUA write, so
  Android uses `pwritev()`. In `submit_ring()` the flag is now `libc::RWF_SYNC` on every target, the same value as before.
- The static libraries are PIC: without it liburcu's thread-locals do not link into a shared library, which an app needs.

## Notes for docs/findings.md
Read in the code, not tested on a device:
- `os/linux_user/blkdev.rs`: `open_flags()` uses O_DIRECT unless BLK_OPEN_BUFFERED; sizes come from st_size for a file and
  BLKGETSIZE64 for a device; also BLKSSZGET and BLKROTATIONAL.
- io_uring: `init()` falls back to synchronous IO when `IoUring::new()` returns an error. Whether Android's seccomp filter
  returns an error or kills the process is unchecked; the same question holds for `keyctl`.
- `os/linux_user/keyring.rs`: a key not found leads to the passphrase prompt (`fs/data/checksum.rs`, `request_key()`).
- sysfs/debugfs: the brief lists them as blockers, but `kobject.rs` and `debugfs.rs` in `os/linux_user` keep in-process
  trees of their own, not `/sys`. Other uses of `/sys`, `/proc` and `/dev` in `fs/` were not searched yet.
- CLI: `rsblkid` and `fuser` are dependencies of `bcachefs-tools`, not of the engine. The CLI check for Android was
  not run, so its errors are only known from the brief.

## Flakes
None seen. A cold Android check takes about 5 minutes, more than a 2 minute command timeout.

## Commits
a07e44b, 7bf3b1a, 2d82f8d, 0090998, 6e74175, 4ffa57e, ff1c190, 0463ae6, 6505ffe, and this HANDOFF/devlog commit.
Not pushed. No uncommitted files, here or in `bcachefs-tools/`.

## Next step
Run `scripts/android-check.sh` as a whole and record the result. Then write `docs/findings.md` from the notes above (first
search `fs/` and `os/linux_user` for `/sys`, `/proc`, `/dev`), then `README.md` and `AGENTS.md`/`CLAUDE.md`. The brief puts the
devlog in `docs/agents/devlog.md`, the wrap-up request in `log/devlog.md`: pick one.
