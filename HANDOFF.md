# HANDOFF

Current state only, at most 60 lines (AGENTS.md section 10). History is in
[docs/agents/devlog.md](docs/agents/devlog.md).

## State
Goals 1 to 5 are met: a normal app reads a bcachefs USB stick on the owner's tablet and shows it to
other apps, read-only. The project now runs with a manager and workers
([manager.md](docs/agents/manager.md)). Hosted CI, Build and CodeQL succeeded at 21f93bc, the last push.

- **Not run on the tablet since:** the fixes of review-goal5 A and B (ROADMAP goal 5), patches 0011 to 0021, D1 and D2.
- **Done 2026-12-23:** D1 of plan-damage: the app opens with `norecovery`; a stick pulled out in the middle of a write opens (before, it was
  refused), any size, by patch 0021 (E15); patch 0020 fixes E9. `read_entire_journal` stays for journals up to 64 MiB (choices).
  Managers take turns with `scripts/manager-turn.sh` (manager.md, *Taking turns*); builds and
  tests go through `heavy.sh` (AGENTS.md section 2).
- **D2 is built, not accepted** (7b8d012, 3477980, 429f604, a546a7f): a file that cannot be trusted is refused at its open. By its worker's
  report no wrong file was given out in 2,013 flips. Missing: `scripts/ci.sh`, most of winbcachefs' images, an independent review.
- **The disk under `/var/tmp` dropped out on 2026-12-23** (USB, too little power with a second drive on the same hub); mounted again the
  same evening, the owner's scrub found no errors. It holds all builds, images, logs and the lock of `heavy.sh`.
- **Shared engine bugs** (`../bcachefs-test-images/docs/engine-findings.md`): our column is up to date (E1 to E15). No engine fix
  for E11 (D2 notices part of it) nor for E12 to E14, opens that never end, which `norecovery` avoids or ends.
- **E3, damage while reading:** the detector is in `fs-read` (G38), reviewed, its seven findings fixed at a9b8fab, where all
  8 gates of `scripts/ci.sh` passed; the fixes were checked by the manager, not reviewed again. D2 uses it in the app: the plan
  is `docs/agents/plan-damage.md`, its section 0 first; the owner's decisions of 2026-12-23 are all in it.
- **Cloud computer:** all 7 gates of baa7f8e passed there with Google's copy of Maven Central (cloud-jobs.md). Our
  `scripts/cloud-setup.sh` with its guard has not run there: it needs the next push.
- **To push (owner):** pushed up to 6b83ca0; the commits after it wait for `scripts/ci.sh`. `bcachefs-test-images`: 8da1bcd (not checked).
- **Uncommitted:** nothing.

## Exact next step
1. `scripts/ci.sh` at b113b77 **failed** in host-smoke's damage test (7 gates passed): with the last key of an extents node gone and the
   checksum right, an entry is missing from the root folder without a sign (`images/damage.log`). The builder's last run had it too; the
   test counts only files. An independent review of D2 runs (`/var/tmp/abfs/d2-review`), looks into this too and runs `sound2.sh`, `cost.sh`.
2. Fix both, `ci.sh` again, correct "gates and cost still open" (plan-damage) and "Not run" (works, devlog), then name the commit to push to the owner. Put the confirmed finding (a lost link target) into the shared notes.
3. D3 and D4 of [plan-damage](docs/agents/plan-damage.md), section 0 first.

Goal 6 ([plan-goal6](docs/agents/plan-goal6.md), answers in [decisions](docs/agents/decisions.md),
2026-12-22: Q1 newest egui, Q4 log, Q5 more file systems, Q6 notification without a step yet): S1, S2, S3 one at a time, S1 with D3. S4 and
later wait for the stick run.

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
None open. Before the languages (English, German, Spanish) or the screen reader are built: tell the owner the approximate lines of code.

## For the owner: told, no answer needed
- Inside a folder another app was given, a link to a folder outside it does not open
  (`SecurityException`), as follows from the decision on links (Q2 = a).
- A move of the upstream pin must redo or drop patch 0010 (G34, android-build.md).
