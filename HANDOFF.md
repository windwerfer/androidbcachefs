# HANDOFF

Current state only, at most 60 lines (AGENTS.md section 10). History is in
[docs/agents/devlog.md](docs/agents/devlog.md).

## State: goals 1, 2 and 3 met; G10 S1-S3 done (patches 0006-0008), S4 not
- Session g10-s3 (2026-12-18): S3 of [plan-g10.md](docs/agents/plan-g10.md) built. Patch 0008
  `sb/io, fs: open devices given as sources` (clone commit b21ca30; `fs/sb/io.rs`, `fs/fs.rs`):
  `DevSpec::{Path, Source}` (Source `#[cfg(not(kernel))]`, D9), `read_super_dev(_to)`,
  `OpenFs::open_devs`/`claim_devs`; old signatures unchanged, damaged-superblock handling
  untouched. `tools/block-source`: `FileSource::open`, `identity()`, `from_fd` (not wired).
  smoke-walk: one private `open_devs` makes the options; `open_engine`, `read_source`, `read_image`
  (by path, Android until S4) go through it; the engine's `io_done` write counter must be 0.
  host-smoke reads all four image kinds through `FileSource`; `--by-path`, `--count-reads`,
  `--gone-after N` (fault source, `tools/host-smoke/src/fault.rs`). Choices in choices.md.
- **Deviation:** the plan's `DevRef` is `DevSpec`: `fs::DevRef` already exists (a member ref).
- **Measured:** the smoke image's block is 512 B; by path the engine sees `st_blksize` 4096 and
  retries buffered (`nochanges,nodirect_io,read_only`); through `FileSource` (512) no retry
  (`nochanges,read_only`); same manifest. Gone at read 63 of 127: exit 1, `data_read_io_err`, no
  panic (also at 0, 1, 5, 20, 100, 126 by hand). No refused bio in any run.
- Gates this session: `cargo check --locked -p bcachefs-kernel` and `cargo check --locked`
  (workspace) exit 0; `cargo test --locked -p bcachefs-kernel block_source` 17 passed;
  `cargo test --locked` in `tools/` 15 passed (9 block-source, 6 host-smoke); clippy on `tools/`
  clean; `scripts/export-patches.sh` 8 patches, 0001-0007 unchanged; `scripts/host-smoke.sh` exit 0
  (log `/var/tmp/abfs/logs/host-smoke-g10-s3.run`); `scripts/android-check.sh` exit 0;
  `scripts/docs-check.sh` exit 0; `scripts/android-build.sh` exit 0 (`.so` exports the JNI entry,
  APK built). `scripts/ci.sh` at 93cdc64: exit 0, "passed: 7 gates" (docs-check, keyutils-check,
  android-check, android-build, host-check, lint, host-smoke 61 s; log
  `/var/tmp/abfs/logs/ci-g10-s3.log`).
- Not run: `scripts/android-smoke.sh` (needs the tablet; not in this brief).
- Earlier state unchanged: `scripts/android-smoke.sh` not run since d04a178; the app
  `org.androidbcachefs.smoke` still installed on the tablet. Canary at 4e07444: patch 0001
  conflicts in `Cargo.toml` at upstream 66f0d49 (G9). G19 images not made.
- Uncommitted: nothing.

## For the owner
- **Code and D6 disagree (not fixed, 0006 stays unchanged):** D6 says a flush or a
  `REQ_PREFLUSH` bio on a source completes as success. The engine's flushes are empty
  `REQ_OP_WRITE | REQ_PREFLUSH` bios (`fs/journal/write.rs`, `fs/init/dev.rs`); 0006's
  `bio::submit` sees op WRITE and refuses them. Only a bare `REQ_OP_FLUSH` succeeds. No read measured
  sends one with `nochanges`. Options: (a) a later patch treats an empty write with `REQ_PREFLUSH`
  as a flush (recommended, small, in `os/block_source/bio.rs`); (b) leave it and correct D6's
  wording. Needed before anything writes or opens without `nochanges`; not before S4.
- "Flushes are counted" is only partly met: a `REQ_OP_FLUSH` never reaches a source, so the walk
  counts what can be seen without engine instrumentation (engine `io_done` writes = 0, no refused
  bio); the unit tests count flush/write bios at the source (0 reads each).
- Contract change beyond D1, D2, D8: none. block-source.md's Read-only names `open_devs` as the
  one constructor (smoke-walk), with `open_engine` and `read_image` calling it.
- From earlier sessions, still open: the B11 contract change (one constructor, R22); upstream bug
  (`format` with a passphrase skips `--source`, not reported); Kotlin layer 2 files, 92 lines,
  kotlin-stdlib and annotations (Apache-2.0), no AndroidX; G17 and G15 before any publication;
  G2 (keyutils fix upstream); moving the pin means redoing 0001.

## Exact next step
S4 of plan-g10.md: Android
through the trait: `tools/android-smoke/rust` `read_image(fd)` builds `FileSource::from_fd(fd)`
(D7), names it `fd:N` and calls `abfs_smoke_walk::read_source`; `scripts/android-build.sh`;
`scripts/android-smoke.sh` on the tablet only when the owner says so.
