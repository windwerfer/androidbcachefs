# HANDOFF

Current state only, at most 60 lines (AGENTS.md section 10). History is in
[docs/agents/devlog.md](docs/agents/devlog.md).

## State: Kotlin dropped (session drop-kotlin, 2026-12-19); gates running
- 124c7b2: owner decision 2026-12-17 "drop Kotlin" in decisions.md. f184b52: the smoke test's
  logic is Rust (`runSmoke(filesDir)`), one Java activity (35 lines), no Kotlin; lockfiles
  rewritten offline, entries only dropped. `cargo test` for abfs-android-smoke: 3 passed.
- Running: `scripts/ci.sh` (log `/var/tmp/abfs/logs/ci-drop-kotlin.log`). Next: its result here,
  the works.md row, the devlog line.

## State: goals 1, 2 and 3 met; G10 S1-S4 built (patches 0006-0009); S4 not run on the tablet
- Session g10-s4 (2026-12-18), commit f6d1d28: `tools/android-smoke/rust` `read_image(fd)` opens
  `FileSource::from_fd(fd)` (D7: `/proc/self/fd/N` reopened `O_RDONLY` with std; the caller's
  descriptor neither kept nor closed), names it `fd:N`, walks it with
  `abfs_smoke_walk::read_source`; an `OpenError` becomes the thrown message. New path dependency
  `abfs-block-source` (our crate); `tools/Cargo.lock` updated with `--offline` (one line). Nothing
  on Android opens by path any more. Patches 0001-0009 and `bcachefs-tools/` unchanged.
- Docs: plan-g10 status, gaps.md G10, works.md (not proved line), ROADMAP goal 2, choices.md
  (new g10-s4 entry; the g10-s3 "until S4" wording is superseded there, not edited: append-only).
- Gates this session: `cargo test --locked` in `tools/` 16 passed (9 block-source, 7 host-smoke);
  `scripts/android-check.sh` exit 0 (log `/var/tmp/abfs/logs/android-check-g10-s4.log`);
  `scripts/android-build.sh` exit 0, `.so` exports `readTree`, needs libz libdl libc (log
  `/var/tmp/abfs/logs/android-build-g10-s4.log`); `scripts/docs-check.sh` exit 0.
  `scripts/ci.sh` at f6d1d28: exit 0, "passed: 7 gates" (log `/var/tmp/abfs/logs/ci-g10-s4.log`).
- Not run: `scripts/android-smoke.sh` (tablet; not in this brief). The trait on Android is built,
  not proved.
- Earlier state unchanged: `scripts/android-smoke.sh` not run since d04a178; the app
  `org.androidbcachefs.smoke` still installed on the tablet. Canary at 4e07444: patch 0001
  conflicts in `Cargo.toml` at upstream 66f0d49 (G9). G19 images not made.
- Uncommitted: nothing.

## For the owner
- **Go-ahead wanted:** S4 needs one `scripts/android-smoke.sh` run on the tablet to be proved
  (the app now reads through `FileSource`, not by path).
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
With the owner's go-ahead only: `scripts/android-smoke.sh` on the tablet (background, log
`/var/tmp/abfs/logs/android-smoke.log`) to prove S4; on success record it in works.md and close
the Android part of G10. Without it: the next unmet goal in ROADMAP.md and the gaps that block it.
