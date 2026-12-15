# Devlog

Append-only, one short entry per session, oldest first. What landed, what is open. Details live in
the documents the entry names, not here.

- 2026-12-14: android-compile-1: engine (11c35f7 + 3 patches) checks, builds and links for aarch64-linux-android API 29; host check passes; gate script not yet run as a whole; README, AGENTS, findings open.
- 2026-12-14: seccomp-probe-1: probe (`tools/seccomp-probe/`, `scripts/seccomp-probe*.sh`) on the Lenovo TB336FU over adb. In an app, io_uring and keyring syscalls are killed by SIGSYS; the rest tested works. Results in docs/probes/seccomp.md. G1 answered.
- 2026-12-15: structure-1: AGENTS.md, CLAUDE.md, README, ROADMAP, five contracts, gaps G1-G12, works, pitfalls, decisions, keyutils PROVENANCE and check, docs-check gate; devlog moved here from `log/`; HANDOFF cut to the current state. Engine gates unchanged (exit 0). Open: G2.
- 2026-12-15: cleanup-1: docs and scripts only. Removed what concerned how the work is managed rather than the project (session tooling and its document, the measured-sessions table, the decision on session limits); AGENTS.md, decisions, gaps (G8 withdrawn), the contracts index, HANDOFF and docs-check reworded to match. No code, patch or third_party file changed.
- 2026-12-15: smoke-host-1: goal 2 host half met: `scripts/make-test-image.sh` (image filled by `bcachefs format --source`, no mount), `tools/host-smoke` (engine read, O_RDONLY, by readdir, lookup and upstream's read path), `scripts/host-smoke.sh` gate with manifest, sha256 and hostile copies; passes twice. G10 partly answered (no patch needed, trait not in the path); G1 notes; new G13, G14. No patch or Android code changed.
