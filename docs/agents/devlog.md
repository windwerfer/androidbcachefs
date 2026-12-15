# Devlog

Append-only, one short entry per session, oldest first. What landed, what is open. Details live in
the documents the entry names, not here.

- 2026-12-14: android-compile-1: engine (11c35f7 + 3 patches) checks, builds and links for aarch64-linux-android API 29; host check passes; gate script not yet run as a whole; README, AGENTS, findings open. Stopped by the usage limit.
- 2026-12-14: seccomp-probe-1: probe (`tools/seccomp-probe/`, `scripts/seccomp-probe*.sh`) on the Lenovo TB336FU over adb. In an app, io_uring and keyring syscalls are killed by SIGSYS; the rest tested works. Results in docs/probes/seccomp.md. G1 answered.
- 2026-12-15: structure-1: AGENTS.md, CLAUDE.md, README, ROADMAP, five contracts, gaps G1-G12, works, pitfalls, decisions, claude-loop, keyutils PROVENANCE and check, docs-check gate; devlog moved here from `log/`; HANDOFF cut to the current state. Engine gates unchanged (exit 0). Open for the manager: G2, G8. Note: e779394 and 4dfe11c carry only the Grok `Assisted-by` line; they are not rewritten.
