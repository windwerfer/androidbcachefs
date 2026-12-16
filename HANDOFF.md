# HANDOFF

Current state only, at most 60 lines (AGENTS.md section 10). History is in
[docs/agents/devlog.md](docs/agents/devlog.md).

## State: goals 1, 2 (host half) and 3 met; session fix-3 in progress
- fix-3 brief (2026-12-16): owner decisions A1-A10, then maintenance items B1-B12, in that order,
  one commit each. No device in this session: `scripts/android-smoke.sh` is not run.
- Done: A1 (panic: catch, then poison; one engine thread, G18 rule in jni-boundary.md),
  A2 (trailers: a pattern with one tool list in docs-check.sh).
- Not run on the tablet: fix-1's R20, fix-2's streaming, A1's poisoning. The app
  `org.androidbcachefs.smoke` was left installed by the last device run (d04a178).

## For the owner
- Contract changes this session (each by an owner decision of 2026-12-16):
  jni-boundary.md: Errors (a caught panic poisons the engine), Threading (one engine thread that
  never exits, G18).
- G17 (kotlin-stdlib, Apache-2.0) and G15 (uniffi, JNA): no decision yet.
- G2: whether and when the linux-keyutils fix is offered upstream (sessions do not file it).

## Gates
- Last full set at 2f5992e (fix-2): host-smoke, android-check, keyutils-check, docs-check exit 0.
- A1: the `.so` builds for aarch64-linux-android; docs-check exit 0.

## Exact next step
Item A3 of the fix-3 brief: decisions.md owner entries only, session choices to
`docs/agents/choices.md`, the contract-correction rule, the three stale contract lines.
