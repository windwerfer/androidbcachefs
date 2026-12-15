# HANDOFF

Current state only, at most 60 lines (AGENTS.md section 10). History is in
[docs/agents/devlog.md](docs/agents/devlog.md).

## Last session: cleanup-1 (2026-12-15), finished

Docs and scripts only. Removed what concerned how the work is managed rather than the project:
session tooling and its document, the measured-sessions table of ROADMAP.md, one decision entry;
G8 withdrawn (number kept). AGENTS.md, decisions, gaps, the contracts index, devlog and
docs-check.sh reworded to match. Gates, 2026-12-15 in the dev container:
- `scripts/docs-check.sh`: exit 0 (18 required files, 17 documents). Relative links and anchors in
  every tracked document checked: none dangling.
- `scripts/android-check.sh` with `/var/tmp/abfs/env.sh`: exit 0, warm (0.42 s of cargo), same
  warnings (log `/var/tmp/abfs/logs/cleanup-1-android.log`).
- `git diff --stat f6721e0..HEAD -- . ':!*.md' ':!scripts' ':!.gitignore'`: empty.

## Session before: structure-1 (2026-12-15)

Docs only; no Rust or Kotlin changed. It produced `AGENTS.md`, `CLAUDE.md`, `README.md`,
`ROADMAP.md`, `docs/contracts/` (five contracts and the index), `docs/{gaps,works,pitfalls}.md`,
`docs/agents/{decisions,devlog}.md`, `third_party/linux-keyutils/PROVENANCE`,
`scripts/keyutils-check.sh` and `scripts/docs-check.sh`.

Gates, all run on 2026-12-15 in the dev container:
- `scripts/docs-check.sh`: exit 0; a negative test in a clone caught a split promise phrase, a time
  estimate, HANDOFF over 60 lines and a commit without trailers.
- `scripts/keyutils-check.sh`: exit 0; an edited README made it fail.
- Host `cargo check --locked -p bcachefs-kernel` and `scripts/android-check.sh`: exit 0 before and
  after, same warnings (logs in `/var/tmp/abfs/logs/`). android-check was warm both times (0.2 s of
  cargo), so its "about 5 minutes cold" is not measured.

Technical choices:
- The keyutils copy is not the crate byte for byte: its Cargo.toml is the crate's Cargo.toml.orig,
  the packaging files are left out and the licence files come from upstream's git. PROVENANCE lists
  this; the check compares after those steps, and only `src/errors.rs` differs.
- `docs-check.sh` does not check the commit identity: a privacy hook refuses a script that holds or
  reads the email address.
- New gaps: G10 (how the engine reads through a block source), G11 (upstream's `panic = "abort"`
  against catching panics at the JNI boundary), G12 (CLI not checked).

## Open questions for the owner
- G2: whether and when the linux-keyutils fix is offered upstream (sessions do not file it).

## State of the project
- The engine (upstream 11c35f7 + 3 patches) type-checks for `aarch64-linux-android` and the host.
  Nothing has run on a phone yet ([docs/works.md](docs/works.md)).
- G1 answered: in an app, io_uring and keyring syscalls are killed by SIGSYS; fix planned in goal 3.

## Exact next step
The next item of [ROADMAP.md](ROADMAP.md): CI and an upstream canary (G9), then goal 2 (host smoke
test, which needs G10 designed first).
