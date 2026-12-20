# HANDOFF

Current state only, at most 60 lines (AGENTS.md section 10). History is in
[docs/agents/devlog.md](docs/agents/devlog.md).

## State: session g5-s10-cleanup (done, ready for the owner's `git push`)
Brief: remove the seccomp probe, SonarCloud all-A fixes, record the USB stick E2E, doc drift
(owner approvals 2026-12-20).

- **Committed:** 709a354 (`tools/seccomp-probe/`, `scripts/seccomp-probe.sh`,
  `seccomp-probe-app.sh` removed; `docs/probes/seccomp.md` kept as the 2026-12-14 record),
  e0eb83e (Sonar: curl `--proto '=https'`, manifest hardening, four suppressions), e1db8c1
  (provider probe, works, G26 status), 5fd08c5 (AGENTS.md section 3, block-source layer 5),
  a10b1ab (README: the stale "no USB support" line), and this bookkeeping commit.
- **SonarCloud:** `curl --proto '=https'` in keyutils-check.sh (S6506) and in lib.sh `fetch` (the
  same `curl -L`; all fetched URLs were https already). `allowBackup="false"` and
  `usesCleartextTraffic="false"` in the debug manifest, `usesCleartextTraffic="false"` in both main
  manifests. `sonar.issue.ignore.multicriteria` e1-e4 (S7688, S6361, S7204, S8570), each limited to
  its files, with its reason. Effect on SonarCloud not seen: it runs after the push.
- **USB E2E recorded:** `usb-provider-smoke.sh --phase both --no-install` 12:27:46Z exit 0
  (15 entries equal, flags 18, writes refused, tree checks, root closed and unlisted after
  unplug) and the owner's Total Commander check, in `docs/probes/provider.md` and works.md.
- **Gates (here, 2026-12-20):** lint.sh ok; docs-check ok; `scripts/ci.sh` on 5fd08c5 (20:01Z): "passed: 7 gates"
  (log `/var/tmp/abfs/logs/ci-g5-s10-cleanup.log`). The manifests' change is built and
  Android-linted by its android-build gate. Nothing on the tablet.
- **Not done:** ROADMAP goal 5 not ticked; G26 not closed (both for the S10 review).

## Exact next step
1. The owner: `git push` (main); watch CI, Build, CodeQL, Audit, SonarCloud. CodeQL "Default
   setup" must be off. Check that SonarCloud shows all A with the four suppressions.
2. Next session: the S10 review of goal 5 (plan-goal5 S10), then the ROADMAP goal 5 checkmark and
   G26's closure.

## For the owner
- **Two suppression reasons differ from the brief** (choices.md 2026-12-20): the scripts are bash,
  not POSIX `#!/bin/sh`, so S7688 (`[[`) is suppressed as a style preference (`[ ]` 122 times,
  `[[` in 4 places), not as a bashism; `third_party/linux-keyutils` is a path dependency of
  `bcachefs-tools/` and `tools/` (their lockfiles lock it), not a member of a root workspace.
  `third_party/**` is already in `sonar.exclusions`, so e4 may never match. If you prefer
  converting the scripts to `[[` over suppressing, say so.
- **G34:** ctutils 0.4.2 (`RUSTSEC-2026-0385`) in both lockfiles, serde_json 1.0.150 upstream;
  the workflows ignore exactly these ids. Recommended: a lock patch in `patches/` (ctutils 0.4.4,
  rustix 1.1.6, serde_json 1.0.157).
- Engine jobs need `ubuntu-26.04` (upstream's `format` refuses 24.04's libblkid).
- Java (E8): only manifest attributes changed; no Java file, no Java library.
- Still open: G33 (a symlink to a directory does not open).
