# HANDOFF

Current state only, at most 60 lines (AGENTS.md section 10). History is in
[docs/agents/devlog.md](docs/agents/devlog.md).

## Last session: structure-1 (2026-12-15), finished

Brief: `prompts/structure-1.md`. Docs only; no Rust or Kotlin changed. All 17 items done, one commit
each: `AGENTS.md`, `CLAUDE.md`, `README.md`, `ROADMAP.md`, `docs/contracts/` (five and the index),
`docs/{gaps,works,pitfalls}.md`, `docs/agents/{decisions,devlog,claude-loop}.md`,
`third_party/linux-keyutils/PROVENANCE`, `scripts/keyutils-check.sh`, `scripts/docs-check.sh`.

Gates, all run on 2026-12-15 in the dev container:
- `scripts/docs-check.sh`: exit 0; negative test in a clone caught a split promise phrase, a time estimate,
  HANDOFF over 60 lines and a commit without trailers.
- `scripts/keyutils-check.sh`: exit 0; an edited README made it fail.
- Host `cargo check --locked -p bcachefs-kernel` and `scripts/android-check.sh`: exit 0 before and
  after, same warnings (logs in `/var/tmp/abfs/logs/`). android-check was warm both times (0.2 s of
  cargo), so its "about 5 minutes cold" is from the brief, not measured here.

Choices made in this session, for the manager to check:
- The keyutils copy is not the crate byte for byte: its Cargo.toml is the crate's Cargo.toml.orig,
  the packaging files are left out and the licence files come from upstream's git. PROVENANCE lists
  this; the check compares after those steps, and only `src/errors.rs` differs.
- `docs-check.sh` does not check the commit identity: a privacy hook refuses a script that holds or
  reads the email address. The manager checks it.
- New gaps found while writing: G10 (how the engine reads through a block source), G11 (upstream's
  `panic = "abort"` against catching panics at the JNI boundary), G12 (CLI not checked).

## Open for the manager
- G2: whether and when the linux-keyutils fix is offered upstream (sessions do not file it).
- G8: run-gated.sh's wrap-up prompt names `log/devlog.md` and stacks HANDOFF sections; until it is
  decided, AGENTS.md wins (claude-loop.md).
- Every run needs the quota variables of claude-loop.md, as the script's defaults are above them.

## State of the project
- The engine (upstream 11c35f7 + 3 patches) type-checks for `aarch64-linux-android` and the host.
  Nothing has run on a phone yet ([docs/works.md](docs/works.md)).
- G1 answered: in an app, io_uring and keyring syscalls are killed by SIGSYS; fix planned in goal 3.

## Exact next step
The brief for the next item of [ROADMAP.md](ROADMAP.md): CI and an upstream canary (G9), then goal 2
(host smoke test, which needs G10 designed first).
