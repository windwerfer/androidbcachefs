# HANDOFF

Current state only, at most 60 lines (AGENTS.md section 10). History is in
[docs/agents/devlog.md](docs/agents/devlog.md).

## State: goals 1, 2 (host half) and 3 met; session fix-3 stopped by the usage limit in B6
- fix-3 brief (2026-12-16): owner decisions A1-A10, then maintenance items B1-B12, one commit each.
  No device in this session: `scripts/android-smoke.sh` was not run.
- Committed: A1 7d04222, A2 3aa2979 + badb658 (docs-check bans a trailer line, not prose), A3
  65a426d, A4 1786e72, A5 14a5dc3, A6 d675f36, A7 8e96995, A8 2f54424, A9 (ci.sh) and A10 0eed6b8
  (A9's own commit is the one before it), devlog for A b65553c, B1 31797cb, B2 d1e5d54, B3 dc82f48,
  B4 0e4e6e3, B5 4e07444.
- Not run on the tablet: fix-1's R20, fix-2's streaming, A1's poisoning, A5's uninstall. The app
  `org.androidbcachefs.smoke` was left installed by the last device run (d04a178); the next run
  removes it.

## Uncommitted (B6, half done; continue from the tree as it is)
- `scripts/upstream-canary.sh` (new): scratch copy under `$ABFS/canary`, upstream HEAD,
  `git am -3` each patch, re-export, tools lockfile, then tools-sync, android-check and host-smoke
  with their own ABFS and target.
- `docs/android-build.md`: the "Moving the upstream pin" section.
- Ran once, 2026-12-16 21:18 UTC, at 4e07444 (log `upstream-canary-fix3.log` under
  `/var/tmp/abfs/logs/`): exit 1. Upstream HEAD 66f0d49 (2026-12-15), 546 commits after the pin.
  **0001 (linux-keyutils `[patch.crates-io]`) conflicts in `Cargo.toml`**: upstream rewrote its
  patch table (funty, fuser, walkdir entries; the num-traits entry is gone). Patches 0002-0005
  and the build were not tried.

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
  at 0e4e6e3; docs-check exit 0. ci.sh was not rerun after B1-B5.

## Exact next step
Finish B6: write the canary result into works.md (the run) and gaps.md G9 (0001 conflicts at
66f0d49), then commit the script, the android-build.md section and those docs. Then B7-B12 in order,
then `scripts/ci.sh` in the background with a log.
