# HANDOFF

Current state only, at most 60 lines (AGENTS.md section 10). History is in
[docs/agents/devlog.md](docs/agents/devlog.md).

## State: goals 1, 2 (host half) and 3 met; G10 S1 built (patch 0006)
- Session g10-s1 (2026-12-17): owner decisions D1-D9 recorded (decisions.md, 868ffab). S1 of
  [plan-g10.md](docs/agents/plan-g10.md) built: patch 0006 `os: block_source, a read-only byte
  source` (clone commit 29a515b): new `os/block_source/{mod,aligned,bio}.rs` (trait
  `BlockSource`, `SourceError`/`IoCause`, `errno()`, `check_range`, `check_geometry`, `bounce`,
  `NamedSource`, `Aligned<R: BlockRead>`, `bio::submit` returning `Submitted`) and one `#[path]`
  line in `os/linux_user/mod.rs`. Nothing calls it yet. Choices in docs/agents/choices.md.
- Gates this session: `cargo test --locked -p bcachefs-kernel block_source` 13 passed;
  `cargo check --locked -p bcachefs-kernel` exit 0; `scripts/android-check.sh` exit 0 (6 patches);
  `scripts/export-patches.sh` (0001-0005 unchanged); `scripts/docs-check.sh` exit 0.
  `scripts/ci.sh` exit 0, "passed: 7 gates" (docs-check, keyutils-check, android-check,
  android-build, host-check, lint, host-smoke; log `/var/tmp/abfs/logs/ci-g10-s1.log`), started
  at 868ffab with patch 0006 already in the clone and `patches/` (committed in b3f2c89 during it).
- `bio::submit` has no unit test (S3's fault source covers it through the engine).
- Earlier state unchanged: `scripts/android-smoke.sh` not run since d04a178; the app
  `org.androidbcachefs.smoke` still installed on the tablet. Canary at 4e07444: patch 0001
  conflicts in `Cargo.toml` at upstream 66f0d49 (G9). G19 images not made.
- Uncommitted: nothing.

## For the owner
- Nothing new from g10-s1.
- From earlier sessions, still open: the B11 contract change (one constructor, R22); upstream bug
  (`format` with a passphrase skips `--source`, not reported); Kotlin layer 2 files, 92 lines,
  kotlin-stdlib and annotations (Apache-2.0), no AndroidX; G17 and G15 before any publication;
  G2 (keyutils fix upstream); moving the pin means redoing 0001.

## Exact next step
Session S2 of plan-g10.md: patch 0007 `linux_user: blkdev reads from a BlockSource` (`Backing`,
`open_source` refusing `BLK_OPEN_WRITE` with `EACCES` (D4), `fd() -> Option<BorrowedFd>` with the
four CLI call sites (D5), the `submit_bio` branch calling `block_source::bio::submit`, flush as
success and other ops `BLK_STS_IOERR` (D6), "refused" printed once per device). Gates:
`scripts/host-smoke.sh` unchanged and passing, `scripts/android-check.sh`, then `scripts/ci.sh`.
A device run of `scripts/android-smoke.sh` only when the owner says so.
