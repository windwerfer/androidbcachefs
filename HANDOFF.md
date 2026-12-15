# HANDOFF

Current state only, at most 60 lines (AGENTS.md, progress documents). History is in
[docs/agents/devlog.md](docs/agents/devlog.md).

## Session: structure-1 (2026-12-15), in progress

Brief: `prompts/structure-1.md` (docs only, no Rust or Kotlin).

### Done
- `.gitignore` (`prompts/*.wrapup.*`), devlog moved to `docs/agents/`, decisions, pitfalls, gaps
  (G1 to G11), works, `third_party/linux-keyutils/PROVENANCE` and `scripts/keyutils-check.sh`,
  `docs/contracts/` (five contracts and the index).

### To do in this session
- `AGENTS.md` and `CLAUDE.md`, `ROADMAP.md`, `README.md`, `docs/agents/claude-loop.md`,
  `scripts/docs-check.sh`; then the gates.

## State of the project
- The engine (upstream 11c35f7 + 3 patches) type-checks for `aarch64-linux-android` and for the
  host. Nothing has run on a phone yet. See [docs/works.md](docs/works.md).
- G1 is answered: in an app, io_uring and keyring syscalls are killed by SIGSYS. The fix is planned
  in roadmap goal 3 ([docs/gaps.md](docs/gaps.md)).

## Exact next step
Write `AGENTS.md`.
