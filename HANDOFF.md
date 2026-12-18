# HANDOFF

Current state only, at most 60 lines (AGENTS.md section 10). History is in
[docs/agents/devlog.md](docs/agents/devlog.md).

## State: goals 1, 2 (host half) and 3 met; G10 S1 and S2 done (patches 0006, 0007)
- Session g10-s2 (2026-12-18): S2 of [plan-g10.md](docs/agents/plan-g10.md) built: patch 0007
  `linux_user: blkdev reads from a BlockSource` (clone commit 07e00e3). `BlockDevice` holds
  `Backing::{Fd, Source}`; `open_source(&NamedSource, mode)` (`BLK_OPEN_WRITE` -> `EACCES`, D4;
  geometry -> `EINVAL`; dev 0, the source's name, size and block size, not rotational);
  `fd() -> Option<BorrowedFd>` (D5) with the CLI's four users changed (dump.rs, image.rs,
  kill_btree_node.rs: an error; sb_display.rs: no model or serial); `submit_bio` hands a source's
  bios to `block_source::bio::submit` (D6 as in 0006) and says a refused or malformed bio once
  per device (two `AtomicBool`s). Nothing calls `open_source` yet. **Deviation:** 0007 also gives
  `BlockSource` and `BlockRead` (0006's files, one line each plus an import) the engine's RCU auto
  traits as supertraits: without them every `Dev` fails to build (docs/pitfalls.md, first entry).
  Choices in docs/agents/choices.md.
- Gates this session: `cargo check --locked -p bcachefs-kernel` and `cargo check --locked`
  (workspace, the CLI) exit 0; `cargo build --locked -p bcachefs-kernel` exit 0;
  `cargo test --locked -p bcachefs-kernel block_source` 17 passed (13 of S1, 4 new
  `open_block_source_*`); `scripts/export-patches.sh` 7 patches, 0001-0006 unchanged.
  `scripts/ci.sh` first run (at 0893a6a, first 0007): FAIL at android-build, exit 101, the
  `Detach` const error above (docs-check, keyutils-check, android-check ok). Second run with the
  fix, at 63f0211: exit 0, "passed: 7 gates" (docs-check, keyutils-check, android-check,
  android-build, host-check, lint, host-smoke 458 s; log `/var/tmp/abfs/logs/ci-g10-s2b.log`).
- The `submit_bio` source branch has no test (S3's fault source covers it through the engine).
- Earlier state unchanged: `scripts/android-smoke.sh` not run since d04a178; the app
  `org.androidbcachefs.smoke` still installed on the tablet. Canary at 4e07444: patch 0001
  conflicts in `Cargo.toml` at upstream 66f0d49 (G9). G19 images not made.
- Uncommitted: nothing.

## For the owner
- Nothing new from g10-s2.
- From earlier sessions, still open: the B11 contract change (one constructor, R22); upstream bug
  (`format` with a passphrase skips `--source`, not reported); Kotlin layer 2 files, 92 lines,
  kotlin-stdlib and annotations (Apache-2.0), no AndroidX; G17 and G15 before any publication;
  G2 (keyutils fix upstream); moving the pin means redoing 0001.

## Exact next step
Session S3 of plan-g10.md: patch 0008 `sb/io, fs: open devices given as sources` (`DevRef`,
`read_super_dev`, `OpenFs::open_devs`/`claim_devs`, the `Source` arm `#[cfg(not(kernel))]`),
`tools/block-source` with `FileSource` and its tests, smoke-walk `open_engine`, host-smoke through
`FileSource` for all four image kinds, a fault source test, block-source.md updated (D1, D2, D8).
Then `scripts/ci.sh`. A device run of `scripts/android-smoke.sh` only when the owner says so.
