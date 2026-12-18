# HANDOFF

Current state only, at most 60 lines (AGENTS.md section 10). History is in
[docs/agents/devlog.md](docs/agents/devlog.md).

## State: goals 1, 2 and 3 met; G10 S1-S3 done (patches 0006-0009), S4 not
- Session g10-flush (2026-12-18): owner decision of 22:58 CET on D6 built. Patch 0009
  `block_source: an empty REQ_PREFLUSH write is a flush` (clone commit c62c463; touches only
  `os/block_source/bio.rs`): an empty `REQ_OP_WRITE` with `REQ_PREFLUSH` (the engine's flush,
  `fs/journal/write.rs` `write_preflush`, `fs/init/dev.rs` `dev_flush`) completes as success with
  no source call. Still refused (`BLK_STS_IOERR`): a write with data, `REQ_PREFLUSH` or not; an
  empty write without `REQ_PREFLUSH` (`REQ_FUA` alone included); discards and other ops. Reads and
  `REQ_OP_FLUSH` unchanged. 0001-0008 byte-for-byte unchanged.
- host-smoke tests: `empty_preflush_write_done_without_the_source` (renamed, expects success);
  new `preflush_write_with_data_refused_without_the_source` (a 4096-byte
  `WRITE|PREFLUSH|FUA` bio built with `BioBox<Bio<Buffer<&[u8]>>>`, refused, 0 reads). Without the
  `bi_size == 0` check the new test fails (checked by hand, then restored).
- Docs: decisions.md (addition under D6), block-source.md Read-only layer 3, works.md, gaps.md
  G10, choices.md (g10-flush).
- Gates this session: `cargo check --locked -p bcachefs-kernel` and `cargo check --locked` exit 0;
  `cargo test --locked -p bcachefs-kernel block_source` 17 passed; `cargo test --locked` in
  `tools/` 16 passed (9 block-source, 7 host-smoke); `scripts/export-patches.sh` 9 patches;
  `scripts/host-smoke.sh` exit 0, no "read-only source" line (log
  `/var/tmp/abfs/logs/host-smoke-g10-flush.log`); `scripts/android-check.sh`,
  `scripts/android-build.sh`, `scripts/docs-check.sh` exit 0. `scripts/ci.sh` at c4307c3: exit 0,
  "passed: 7 gates" (docs-check 3 s, keyutils-check, android-check, android-build 18 s,
  host-check, lint 25 s, host-smoke 66 s; log `/var/tmp/abfs/logs/ci-g10-flush.log`).
- Not run: `scripts/android-smoke.sh` (needs the tablet; not in this brief).
- Earlier state unchanged: `scripts/android-smoke.sh` not run since d04a178; the app
  `org.androidbcachefs.smoke` still installed on the tablet. Canary at 4e07444: patch 0001
  conflicts in `Cargo.toml` at upstream 66f0d49 (G9). G19 images not made.
- Uncommitted: nothing.

## For the owner
- **Contract change (wording):** block-source.md Read-only layer 3 now names the empty
  `REQ_PREFLUSH` write as a flush and says a write with data is refused, `REQ_PREFLUSH` or not.
- "Flushes are counted" is only partly met: neither a `REQ_OP_FLUSH` nor (since 0009) an empty
  `REQ_PREFLUSH` write is said or counted at a source; the walk checks engine `io_done` writes = 0
  and no refused bio; the unit tests count source reads per bio (0 each).
- From earlier sessions, still open: the B11 contract change (one constructor, R22); upstream bug
  (`format` with a passphrase skips `--source`, not reported); Kotlin layer 2 files, 92 lines,
  kotlin-stdlib and annotations (Apache-2.0), no AndroidX; G17 and G15 before any publication;
  G2 (keyutils fix upstream); moving the pin means redoing 0001.

## Exact next step
S4 of plan-g10.md: Android
through the trait: `tools/android-smoke/rust` `read_image(fd)` builds `FileSource::from_fd(fd)`
(D7), names it `fd:N` and calls `abfs_smoke_walk::read_source`; `scripts/android-build.sh`;
`scripts/android-smoke.sh` on the tablet only when the owner says so.
