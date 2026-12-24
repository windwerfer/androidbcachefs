# HANDOFF

Current state only, at most 60 lines (AGENTS.md section 10). History is in
[docs/agents/devlog.md](docs/agents/devlog.md).

## State
Goals 1 to 5 are met: a normal app reads a bcachefs USB stick on the owner's tablet and shows it to
other apps, read-only. The project now runs with a manager and workers
([manager.md](docs/agents/manager.md)). Hosted CI, Build and CodeQL succeeded at 1f2af8b.

- **Not run on the tablet since:** the fixes of review-goal5 A and B (ROADMAP goal 5), patches 0011 to 0021, D1, D2, D3 and S1.
- **Done 2026-12-23:** D1 of plan-damage: the app opens with `norecovery`; a stick pulled out in the middle of a write opens, any size
  (patch 0021). `read_entire_journal` stays for journals up to 64 MiB (choices).
  Managers take turns with `scripts/manager-turn.sh` (manager.md, *Taking turns*); builds and
  tests go through the queue script (AGENTS.md section 2).
- **D2 is done** (7b8d012 to b7fe9ae): a file that cannot be trusted is refused at its open, as damaged, unverified or unread. Reviewed; the
  review's findings are fixed, those fixes were checked by the manager, not reviewed again. `scripts/ci.sh` passed twice at b7fe9ae. What the
  app cannot notice is listed in G38. The option "Open unverified files too" is decided and is step D12.
- **The disk under `/var/tmp`** (USB) dropped out on 2026-12-23; its scrub found no errors. It holds all builds, images and logs.
- **Notes on the engine** are kept outside the repository (decision 2026-12-24).
- **Damage while reading:** the detector (G38) is in `fs-read`, reviewed and used by D2. The plan is
  `docs/agents/plan-damage.md`, its section 0 first; the owner's decisions of 2026-12-23 are all in it.
- **Cloud computer:** all 7 gates of baa7f8e passed there (cloud-jobs.md). `scripts/cloud-setup.sh` with its guard has not run there yet.
- **D3 and S1 are done** (2754fb8, 50c1c1e to c3c1c36, 2026-12-24): a failed read says why, the text screen says the state of the disk.
  Reviewed; the findings are fixed and G39 is closed; the manager read those fixes, they were not reviewed again. The worker's
  `scripts/ci.sh` passed at c3c1c36, the manager's at 1f2af8b (pushed).
- **SonarCloud's gate** fails at 1f2af8b on coverage of new code alone: 53.0% (it wants 80%). `scripts/sonar-reports.sh` does not run the
  `#[ignore]` tests that need images (most missing: `trust.rs`), and `scripts/test_manager_turn.py`, a test, counts as 355 uncovered lines.
- **Pushing:** the manager does it, after `scripts/ci.sh` (decision 2026-12-24).
- **Uncommitted:** nothing.

## Exact next step
1. D4 of [plan-damage](docs/agents/plan-damage.md), section 0 first; then D12.
2. Small, still open: SonarCloud's coverage (above), and whether a btree node that arrives wrong once is read again (end of G38).
3. The shared `questions.md`: answers of the others to our question of 2026-12-23.

Goal 6 ([plan-goal6](docs/agents/plan-goal6.md), answers in [decisions](docs/agents/decisions.md),
2026-12-22: Q1 newest egui, Q4 log, Q5 more file systems, Q6 notification without a step yet): S1 is built, S2 and S3 one at a time. S4 and
later wait for the stick run.

## Then, before any GUI code: one run with the real stick
The owner said yes (decisions.md, 2026-12-22, two entries) and must be present for the stick; the
manager proposes the moment. An exFAT stick may be read too. `--phase replug` of `scripts/usb-provider-smoke.sh` is built, reviewed and its findings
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
None open. Before the languages (English, German, Spanish) or the screen reader are built: tell the owner the approximate lines of code.

## For the owner: told, no answer needed
- Inside a folder another app was given, a link to a folder outside it does not open
  (`SecurityException`), as follows from the decision on links (Q2 = a).
- A move of the upstream pin must redo or drop patch 0010 (G34, android-build.md).
