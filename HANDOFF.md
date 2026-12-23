# HANDOFF

Current state only, at most 60 lines (AGENTS.md section 10). History is in
[docs/agents/devlog.md](docs/agents/devlog.md).

## State
Goals 1 to 5 are met: a normal app reads a bcachefs USB stick on the owner's tablet and shows it to
other apps, read-only. The project now runs with a manager and workers
([manager.md](docs/agents/manager.md)). Hosted CI, Build and CodeQL succeeded at 21f93bc, the last push.

- **Not run on the tablet since:** the fixes of review-goal5 A and B (ROADMAP goal 5), patches 0011 to 0019.
- **Running (2026-12-23):** the detector's review said "accept after fixes" (failed device reads count as "not
  damage" while answers are wrong; `/var/tmp/abfs/review-e3`): one worker fixes it, the review's new engine
  bugs are E12 to E14 there (B was E9). Then plan-damage D1, with winbcachefs' patch 0013. Done: `scripts/engine-tests.sh` (28 tests of
  patches 0006, 0007, 0011 to 0019). Managers take turns with `scripts/manager-turn.sh` (manager.md, *Taking turns*); builds and
  tests go through `heavy.sh` (AGENTS.md section 2).
- **Shared engine bugs** (`../bcachefs-test-images/docs/engine-findings.md`): E1, E2, E4 to E8 fixed by patches 0011 to 0019
  (G37), reviewed. Open: E9 (winbcachefs fixes it), E10 (panic) and E11 (silent loss), found here, no fix;
  reproduce with `/var/tmp/abfs/findings/try.sh`. The owner has not said who fixes E10; winbcachefs' manager was proposed.
- **E3, damage while reading:** the detector is in `fs-read` (9f91a6b, G38); `scripts/ci.sh` passed at fbb3985. The app does
  not show it yet. The plan for showing it, and for rescue, is `docs/agents/plan-damage.md` (rules R1 to R8, decisions 2026-12-23);
  revised for the strict rule (its section 0). All its questions are answered (decisions 2026-12-23). Copy nothing from winbcachefs' `lost-data`
  before it is merged.
- **Cloud computer:** all 7 gates of baa7f8e passed there with Google's copy of Maven Central (cloud-jobs.md). Our
  `scripts/cloud-setup.sh` with its guard has not run there: it needs the next push.
- **To push (owner):** 8fe339e is reviewed; later commits after the detector's review. `bcachefs-test-images`: 373f3a2.
- **Uncommitted, keep:** the detector's fixes (8 files; copy `/var/tmp/abfs/e3-fix/uncommitted/worktree.diff`). Their worker was
  stopped at a usage limit, before its last measurements and `ci.sh`.

## Exact next step
After E3: goal 6, [plan-goal6](docs/agents/plan-goal6.md), with the owner's answers in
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
Damaged files are decided (decisions.md, 2026-12-22). Told the owner, no objection yet: a damaged folder opens with a
warning; the app also warns when files only may be wrong; a rescue mode ends when the stick is unplugged.

Before the languages (English, German, Spanish) or the screen reader are built: tell the owner the
approximate lines of code.

## For the owner: told, no answer needed
- Inside a folder another app was given, a link to a folder outside it does not open
  (`SecurityException`), as follows from the decision on links (Q2 = a).
- A move of the upstream pin must redo or drop patch 0010 (G34, android-build.md).
