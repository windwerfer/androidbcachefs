# HANDOFF

Current state only, at most 60 lines (AGENTS.md section 10). History is in
[docs/agents/devlog.md](docs/agents/devlog.md).

## State
Goals 1 to 5 are met: a normal app reads a bcachefs USB stick on the owner's tablet and shows it to
other apps, read-only. The project now runs with a manager and workers
([manager.md](docs/agents/manager.md)). Hosted CI, Build and CodeQL succeeded at d95f325, the last push
that was not documents only.

- **Not run on the tablet since:** the fixes of review-goal5 A and B with the real stick
  (`Provider.release`, symlinks to directories; ROADMAP goal 5).
- **Uncommitted:** nothing.

## Exact next step
Plan goal 6, the minimal GUI: a planning worker writes `docs/agents/plan-goal6.md` (parts, small
steps, a gate command for each ROADMAP item, whether naming NTFS, exFAT and partition tables is
small, the dependencies egui brings with their licences, the Java it needs, the owner's questions).
No code before the owner has answered them.

## Then, before any GUI code: one run with the real stick
The owner said yes (decisions.md, 2026-12-22) and must be present. First find out, without the tablet,
what `scripts/usb-provider-smoke.sh --phase both` covers of the two fixes above, whether the stick holds
a symlink to a directory, and what the owner must do by hand (replug). Then agree on a moment and list
the steps. It does not hold up the plan.

## Questions to the owner
None open.

## For the owner: told, no answer needed
- The workflow commits up to 21f93bc are pushed; they change `scripts/`, so hosted CI runs on them. The
  manager looks at its result first. `scripts/ci.sh` was not run as a whole for them, only docs-check
  and lint.
- Java growth in goal 5's fixes (no new file): `ProxyRead` keeps a handle and releases it,
  `UsbVolumes.openDevice` +5 lines, debug-only `ProviderCheck` +14.
- Inside a folder another app was given, a link to a folder outside it does not open
  (`SecurityException`), as follows from the decision on links (Q2 = a).
- A move of the upstream pin must redo or drop patch 0010 (G34, android-build.md).
