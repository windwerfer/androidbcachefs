# HANDOFF

Current state only, at most 60 lines (AGENTS.md section 10). History is in
[docs/agents/devlog.md](docs/agents/devlog.md).

## State: goals 1, 2 (host half) and 3 met; session fix-3 in progress
- fix-3 brief (2026-12-16): owner decisions A1-A10, then maintenance items B1-B12, in that order,
  one commit each. No device in this session: `scripts/android-smoke.sh` is not run.
- Done: A1 (panic: catch, then poison; one engine thread, G18 rule in jni-boundary.md),
  A2 (trailers: a pattern with one tool list in docs-check.sh), A3 (decisions.md owner-only,
  `docs/agents/choices.md`, contract-correction rule, three stale contract lines fixed), A4 (CI
  and canary step before goal 5 in ROADMAP), A5 (android-smoke.sh uninstalls by default, `--keep`;
  not run: no device), A6 (Rust pin policy in android-build.md), A7 (file-data read in
  `tools/smoke-walk/src/read.rs`, no `#[path]` include; G10's direction recorded), A8 (G15, G17:
  decide before any publication), A9 (`scripts/ci.sh`: 5 gates, no device), A10 (kernel-written
  image: later, by the owner; G14), B1 (toolchain versions in the gate logs; G4 answered), B2
  (one `ABFS` root in lib.sh, `LOG=`, adb from `$ADB`/`PATH`, no server default; adb note), B3
  (all downloads through `fetch`; the probe app on android-toolchain.sh's SDK and JDK), B4
  (`scripts/android-build.sh`, a gate and in ci.sh), B5 (`scripts/tools-sync.sh` in android-check
  and host-smoke).
- Not run on the tablet: fix-1's R20, fix-2's streaming, A1's poisoning, A5's uninstall. The app
  `org.androidbcachefs.smoke` was left installed by the last device run (d04a178); the next run
  removes it.

## For the owner
- Contract changes this session (each by an owner decision of 2026-12-16):
  jni-boundary.md: Errors (a caught panic poisons the engine), Threading (one engine thread that
  never exits, G18). contracts/README.md: rule 1 (the owner hears of every change), rule 2 new
  (factual corrections need no decision). Factual corrections: jni-boundary *Checks* names
  android-smoke.sh; code-quality *Gates* points at android-build.md and G16; code-quality rule 1
  names choices.md as a place for a workaround's reason. test-images.md: how images reach and
  leave the tablet (decision "tablet clean-up").
- G17 (kotlin-stdlib, Apache-2.0) and G15 (uniffi, JNA): decide before any publication.
- G2: whether and when the linux-keyutils fix is offered upstream (sessions do not file it).

## Gates
- Last full set at 2f5992e (fix-2): host-smoke, android-check, keyutils-check, docs-check exit 0.
- A1: the `.so` builds for aarch64-linux-android; docs-check exit 0.
- A7: `scripts/host-smoke.sh` exit 0, all hostile cases, 14 entries match the manifest; the `.so`
  builds (log `host-smoke-fix3-a7.out` under `/var/tmp/abfs/logs/`).
- A9 at 2f54424 + ci.sh: `scripts/ci.sh` exit 0, 5 gates (log `ci-fix3-a9.log`); with a banned
  phrase in an untracked doc it stopped at docs-check, exit 1.

## Exact next step
Item B6 of the fix-3 brief: `scripts/upstream-canary.sh` (scratch clone under `$ABFS`, upstream
HEAD, `git am -3` the series, build and host-smoke if it applies), a "moving the pin" procedure;
run it once and record the result.
