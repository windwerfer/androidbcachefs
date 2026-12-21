# HANDOFF

Current state only, at most 60 lines (AGENTS.md section 10). History is in
[docs/agents/devlog.md](docs/agents/devlog.md).

## State: session docs-cli-ready done; docs only, gates green, nothing pushed
The repository now carries the owner's standing rules and the post-goal-5 plan, so any CLI can
continue from it.

- **Commits:** 654d88c (decisions.md: *standing rules* 2026-12-21: push, tablet, upstream, the
  deferred list, small steps; *after goal 5* 2026-12-20: goal 6, G27, G30, shared test images,
  5 GB stick; rules already there not repeated), 6728d5a (ROADMAP goal 6 and *Beside goal 6*;
  G27 and G30 status; usb-stick.md 5 GB line), 795b279 and c81e65b (AGENTS.md *Start here*, the
  no-bot-material rule, section 5 points to the deferred list), then this bookkeeping commit.
- **What ran (dev container, 2026-12-21):** `scripts/docs-check.sh` ok after each commit;
  `scripts/lint.sh` exit 0 (log `/var/tmp/abfs/logs/lint-docs-cli-ready.log`). No code changed,
  so ci.sh was not run. Nothing on the tablet.
- **Uncommitted:** nothing (only the untracked `tools/target/`).

## Exact next step
The owner pushes (and checks that SonarCloud shows no shell:S7688 issue and the hosted CI is
green). Then goal 6 planning: a plan for the minimal GUI (ROADMAP goal 6), with its gate
commands and the owner's questions, before any code.

## For the owner
- shellcheck now enforces `[[ ]]` in the lint gate (`require-double-brackets`), and
  code-quality rule 7 says so (revision row 2026-12-21, citing your decision). Say if you want
  only the conversion without the enforcement.
- G34: the lock patch is 0010, the hosted audit ignores nothing now. A pin move must redo or drop
  0010 (android-build.md, *Moving the upstream pin*, step 2).
- Java growth (no new file, E8, session A): `ProxyRead` keeps a handle, `onRelease` calls a new
  native `Provider.release`; `Provider.open` returns `long[]`; `openDocument` releases on failure.
- Java growth (no new file, session F): `UsbVolumes.openDevice` +5 lines (a `finally`),
  debug-only `ProviderCheck` +14 (`remove`).
- Goal 5 was checked counting finding 9 (`known` keeps every listed entry) as settled without a
  gap, as the review said. Say if you want a gap for it.
- A tree URI rooted at a directory holding a symlink to a directory elsewhere does not hold the
  target (Q2 = a): tapping the link inside such a tree gets `SecurityException`.
- **Two suppression reasons differ from the brief** (choices.md 2026-12-20, session g5-s10); the
  S7688 one is gone with e1.
- Goal 6's GUI items are recorded as unchecked gates without commands; the "Beside goal 6" G30
  line is no checkbox, as `usbfs.rs` already detaches the kernel's driver. Say if you want it
  otherwise.
- Engine jobs need `ubuntu-26.04` (upstream's `format` refuses 24.04's libblkid).
