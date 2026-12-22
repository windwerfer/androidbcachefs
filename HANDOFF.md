# HANDOFF

Current state only, at most 60 lines (AGENTS.md section 10). History is in
[docs/agents/devlog.md](docs/agents/devlog.md).

## State
Goals 1 to 5 are met: a normal app reads a bcachefs USB stick on the owner's tablet and shows it to
other apps, read-only. The project now runs with a manager and workers
([manager.md](docs/agents/manager.md)). Hosted CI, Build and CodeQL succeeded at 21f93bc, the last push.

- **Not run on the tablet since:** the fixes of review-goal5 A and B (ROADMAP goal 5), patches 0011 to 0019.
- **Running:** nothing. Managers take turns with `scripts/manager-turn.sh` (manager.md, *Taking turns*);
  builds, tests and fuzz runs go through `heavy.sh` (AGENTS.md section 2).
- **First job, from the owner (2026-12-22), the shared engine bugs** (`../bcachefs-test-images/docs/engine-findings.md`):
  E1, E2, E4 to E8 are fixed by patches 0011 to 0019 (4cf89c2, G37); `scripts/ci.sh` passed at 2ed8c1a. Reviewed: no
  regression, but a panic and a silent loss they do not cover (G37), not in the shared list yet. To do: a fix for the panic
  (ask winbcachefs' manager first, through the owner), a gate that runs the patches' tests.
  E9 is being fixed by winbcachefs, not here.
- **E3: our app is affected and tells nobody** (2026-12-22, `abfs-host-smoke`, 134 runs with one flipped bit in btree
  nodes of the smoke image: 8 gave a wrong answer with exit 0, 25 more an error only at close). `btree_lost_data` is not
  enough. The detector is written but not committed (G38 in the uncommitted gaps.md says what
  it finds); its worker was stopped at the usage limit. Next: a fresh worker finishes it (`scripts/ci.sh`, the test
  failing without the detector, documents, commits), then a review. Then, after the owner's answers below: the state on the screen and
  in the root's summary, `EXTRA_ERROR` on a listing, EIO for a read over a lost piece; copy nothing from winbcachefs'
  branch `lost-data` before it is merged.
- **Uncommitted, the detector, keep it:** `tools/fs-read`, `tools/app/rust` (new `damage.rs` in both), `scripts/host-smoke.sh`,
  `make-test-image.sh`, docs (choices, plan-goal6, architecture, gaps, pitfalls).
- Reproduce G37's two bugs: `/var/tmp/abfs/findings/try.sh`. Owner asked: delete `/var/tmp/abfs/review-engine`? Add both to the list?

## Exact next step
After the first job: goal 6, [plan-goal6](docs/agents/plan-goal6.md), with the owner's answers in
[decisions](docs/agents/decisions.md) (2026-12-22), which change Q1 (newest egui),
Q4 (log), Q5 (more file systems) and Q6 (notification with "Open"; the plan has no step for it yet). Brief S1,
S2, S3, one at a time; S1's wording also needs E3's result. S4 and later wait for the stick run.

## Then, before any GUI code: one run with the real stick
The owner said yes (decisions.md, 2026-12-22, two entries) and must be present for the stick; the
manager proposes the moment, after the engine fixes. An exFAT stick may be read too. `--phase replug` of `scripts/usb-provider-smoke.sh` is built, reviewed and its findings
fixed (5b46b89 to e1269f3); it ran only against a stubbed adb. The review's fixes were not reviewed again.
`scripts/ci.sh` passed at b9d09ee; after that only this script and documents changed (lint, docs-check ok).
The APK of b9d09ee is in `/var/tmp/abfs/build/app/gradle/outputs/apk/debug/`. In this order:
1. Tablet over USB, no stick: `--phase image --keep`: installs the app, and is the rehearsal of the changed
   script on a real adb. Then adb over Wi-Fi (android-build.md).
2. G33, image `links` (`/var/tmp/abfs/images/links/links.img`, pushed with `run-as`, opened by
   `DebugImageActivity`): in Files, `links/dir` shows `level1` and `top.txt`; `chain`, `chain2`, `up` open;
   `broken`, `escape`, `absolute`, `loop-a`, `loop-b` are absent. No self-check: `links/up` loops.
3. The stick, in the owner's terminal, `--no-install --serial IP:PORT`: `--phase replug`, then `both`.

## Questions to the owner
1. A damaged folder: show what is readable, with a warning? Recommended: yes. 2. A file with a lost piece: a read error,
zeroes only in a later rescue mode? Recommended: yes. 3. Warn also when the files may still be right? Recommended: yes.

Before the languages (English, German, Spanish) or the screen reader are built: tell the owner the
approximate lines of code.

## For the owner: told, no answer needed
- Inside a folder another app was given, a link to a folder outside it does not open
  (`SecurityException`), as follows from the decision on links (Q2 = a).
- A move of the upstream pin must redo or drop patch 0010 (G34, android-build.md).
