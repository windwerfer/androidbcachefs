# HANDOFF

Current state only, at most 60 lines (AGENTS.md section 10). History is in
[docs/agents/devlog.md](docs/agents/devlog.md).

## State: goals 1, 2 (host half) and 3 met; G10 planned, not built
- Session plan-g10 (2026-12-17, plan only, stopped by the usage limit after the plan): the design
  for the block-source hook is committed as [docs/agents/plan-g10.md](docs/agents/plan-g10.md)
  (e09543f). No code, patch or contract changed.
- Proposed: trait `BlockSource` (size, logical block size, `read_at`) with `SourceError` and one
  `errno()` in new upstream files `os/block_source/` (patch 0006, with the bio-to-`read_at` layer
  and an `Aligned` whole-block adapter); `BlockDevice` gets a `Source` backing and `open_source`
  (0007); `read_super_dev` / `OpenFs::open_devs` take a `DevRef` (0008), old signatures unchanged;
  `FileSource` in a new crate `tools/block-source`. Sessions S1-S4 in the plan, section 7.
- Earlier state unchanged: `scripts/ci.sh` exit 0 at e4a723e (7 gates); `scripts/android-smoke.sh`
  not run since d04a178 (untried there: R20, streaming, poisoning, uninstall); the app
  `org.androidbcachefs.smoke` still installed on the tablet. Canary at 4e07444: patch 0001
  conflicts in `Cargo.toml` at upstream 66f0d49 (G9). G19 images (snapshot, older tools) not made.
- Gates this session: `scripts/docs-check.sh` exit 0 (before the plan commit). ci.sh not run (docs
  only).
- Uncommitted: HANDOFF.md and docs/agents/devlog.md (this bookkeeping), if the commit below did not
  land; nothing else.

## For the owner
- **G10 decisions D1-D9**, each with a recommendation, in plan-g10.md *Decisions for the owner*:
  D1 contract: size and block size as plain values checked at construction (not `Result`);
  D2 contract: close is `Drop` only; D3 trait and bio layer as new upstream files
  `os/block_source/`, our sources in `tools/block-source`; D4 a source open asking for write gets
  `EACCES`; D5 `BlockDevice::fd()` panics for a source-backed device (CLI only); D6 a flush on a
  source succeeds without IO, writes and discards fail; D7 `FileSource` reopens
  `/proc/self/fd/N` (std only, no new dependency); D8 contract text of block-source.md
  *Read-only* corrected in S3; D9 the kernel build of `fs/` stays unchecked until offered upstream.
- From earlier sessions, still open: the B11 contract change (one constructor, R22); upstream bug
  (`format` with a passphrase skips `--source`, not reported); Kotlin layer 2 files, 92 lines,
  kotlin-stdlib and annotations (Apache-2.0), no AndroidX; G17 and G15 before any publication;
  G2 (keyutils fix upstream); moving the pin means redoing 0001.

## Exact next step
Owner answers D1-D9. Then session S1 of plan-g10.md: patch 0006 (`os/block_source/`: trait,
error, `errno`, checks, `Aligned`, `bio::submit`) with its unit tests; gate
`cd bcachefs-tools && cargo test --locked -p bcachefs-kernel block_source`, then `scripts/ci.sh`.
A device run of `scripts/android-smoke.sh` only when the owner says so.
