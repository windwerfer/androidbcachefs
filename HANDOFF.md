# HANDOFF

Current state only, at most 60 lines (AGENTS.md section 10). History is in
[docs/agents/devlog.md](docs/agents/devlog.md).

## State: goals 1, 2 (host half) and 3 met; session fix-4 stopped by the usage limit in B7
- fix-3 brief (2026-12-16): owner decisions A1-A10, then maintenance items B1-B12, one commit each.
  fix-4 (2026-12-16) continues from B6; it must also record two owner entries (G17: a UI leaving
  Kotlin becomes Rust/egui plus minimal Java glue; Kotlin growth rule: report new Kotlin files,
  Kotlin growth or AndroidX/Apache-2.0 dependencies in "For the owner"). Not recorded yet.
  No device in either session: `scripts/android-smoke.sh` not run.
- Committed: A1 7d04222, A2 3aa2979 + badb658, A3 65a426d, A4 1786e72, A5 14a5dc3, A6 d675f36,
  A7 8e96995, A8 2f54424, A9 0b6259e, A10 0eed6b8, B1 31797cb, B2 d1e5d54, B3 dc82f48,
  B4 0e4e6e3, B5 4e07444, B6 f87105f, B7 first commit (shared Rust manifest) 3874c7b.
- Not run on the tablet: fix-1's R20, fix-2's streaming, A1's poisoning, A5's uninstall. The app
  `org.androidbcachefs.smoke` was left installed by the last device run (d04a178); the next run
  removes it.
- Canary (B6), 2026-12-16 at 4e07444: upstream HEAD 66f0d49, 546 commits after the pin; patch 0001
  conflicts in `Cargo.toml` (upstream rewrote its `[patch.crates-io]` table). gaps.md G9.
- Uncommitted: none. B7's second commit (clippy and shellcheck gates) not started in the tree.
  Found for it: shellcheck is not installed; release v0.10.0
  `shellcheck-v0.10.0.linux.x86_64.tar.xz` from koalaman/shellcheck's GitHub releases has sha256
  `6c881ab0698e4e6ea235245f22832860544f17ba386442fe7e9d629f8cbedf87` (downloaded once, not kept),
  usable through lib.sh `fetch` with strip 1. shellcheck is GPL-3.0, a dev-only tool, not shipped.

## For the owner
- Contract changes this session: jni-boundary.md Errors (a caught panic poisons the engine) and
  Threading (one engine thread that never exits, G18); contracts/README.md rule 1 (the owner hears
  of every change) and rule 2 (factual corrections need no decision); test-images.md (how images
  reach and leave the tablet), all by owner decisions of 2026-12-16. Factual corrections:
  jni-boundary *Checks*, code-quality *Gates*, test-images adb set-up. code-quality rule 1 names
  choices.md as a place for a workaround's reason.
- The canary result above: moving the pin means redoing 0001 against upstream's new patch table
  and checking whether `tools/Cargo.toml` still needs the num-traits entry.
- G17 (kotlin-stdlib, Apache-2.0) and G15 (uniffi, JNA): decide before any publication.
- G2: whether and when the linux-keyutils fix is offered upstream (sessions do not file it).

## Gates (dev container, 2026-12-16)
- At 2f54424 + ci.sh: `scripts/ci.sh` exit 0 (5 gates); it stopped at docs-check with exit 1 when
  an untracked doc had a banned phrase.
- At 4e07444: android-check.sh and host-smoke.sh exit 0 with tools-sync; android-build.sh exit 0
  at 0e4e6e3; docs-check exit 0. At 3874c7b's tree: host-smoke.sh and android-build.sh exit 0
  (logs `host-smoke-fix4-b7.log`, `android-build-fix4-b7.out`). ci.sh not rerun since 2f54424.

## Exact next step
B7 second commit: a lint gate (`cargo clippy --locked` on `tools/` with `RUSTC_BOOTSTRAP`, and
shellcheck fetched as above, on `scripts/*.sh`), added to ci.sh and the AGENTS gates table. Then
B8-B12, the two owner entries (decisions.md, G17, AGENTS.md or code-quality.md), and
`scripts/ci.sh` in the background with a log.
