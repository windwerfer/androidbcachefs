# HANDOFF

Current state only, at most 60 lines (AGENTS.md section 10). History is in
[docs/agents/devlog.md](docs/agents/devlog.md).

## State: session sh-double-bracket done; all gates green, nothing pushed
Owner decision 2026-12-21: the bash scripts test with `[[ ]]` and SonarCloud's shell:S7688 is
no longer suppressed.

- **Commits:** 89867e7 (decisions.md: the decision), 9cff591 (every `[ ]` in `scripts/*.sh`
  became `[[ ]]`, quoting kept; `scripts/lint.sh` runs shellcheck with
  `--enable=require-double-brackets` (SC2292) so a new `[ ]` fails lint; code-quality rule 7 and
  *Gates*, AGENTS.md section 3 lint row; choices.md entry superseding the 2026-12-20 S7688 note),
  bedc9f4 (`sonar-project.properties`: e1 removed; e2 to e4 untouched), bdb0322 (lint.sh: a
  rewrapped comment began with `# shellcheck`, which shellcheck reads as a directive: SC1073;
  pitfall added), then the bookkeeping commit (works.md, pitfalls, devlog, this file).
- **works.md:** the 66f0d49 pin row says 10 patches; the owner's runs on 3f29d1d recorded
  (`scripts/ci.sh` "passed: 7 gates"; `usb-provider-smoke.sh --phase image --no-install` on the
  TB336FU passed: 14 entries equal `smoke.manifest`, write modes refused, tree URI and
  `isChildDocument` ok); this session's ci.sh at bdb0322.
- **What ran (dev container, 2026-12-21):** `scripts/ci.sh` at bedc9f4: FAIL at lint (SC1073,
  above; log `/var/tmp/abfs/logs/ci/lint.log` was overwritten by the next run). After the fix,
  `scripts/ci.sh` at bdb0322: "passed: 7 gates" (docs-check, keyutils-check, android-check,
  android-build, host-check, lint with "shellcheck on 22 scripts", host-smoke "passed"; log
  `/var/tmp/abfs/logs/ci-sh-double-bracket.log`). docs-check ok on the final commit.
  Nothing on the tablet. SonarCloud's view of S7688 is seen only after the owner's push.
- **Uncommitted:** nothing (only the untracked `tools/target/`).

## Exact next step
The owner pushes; check that SonarCloud shows no shell:S7688 issue and the hosted CI is green.
Then the post-Goal-5 work: the minimal GUI, G27, G30.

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
- Engine jobs need `ubuntu-26.04` (upstream's `format` refuses 24.04's libblkid).
