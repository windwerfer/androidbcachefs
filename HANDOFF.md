# HANDOFF

Current state only, at most 60 lines (AGENTS.md section 10). History is in
[docs/agents/devlog.md](docs/agents/devlog.md).

## State
Goals 1 to 5 are met: a normal app reads a bcachefs USB stick on the owner's tablet and shows it to
other apps, read-only. The project runs with a manager and workers ([manager.md](docs/agents/manager.md)).
GitHub's `main` is at 1f2af8b; all commits after it are here only.

- **The run with the real stick is done** (2026-12-24, all phases passed, [works](docs/works.md#provider-smoke-test)), with D1 to D4, S1 and patches up to
  0021. So S4 of plan-goal6, the first GUI code, may start. Not looked at on the tablet: the text screen, a damaged disk.
- **D1, D2, D3 and S1 are done** and reviewed; what the app cannot notice is in G38.
- **D4** (the list of damaged files, 1d9f394 to 990f602): built, `scripts/ci.sh` passed at 990f602 (8 gates). Its review found 2 medium and
  5 low findings: another disk's list shown when the user-visible UUID and `seq` are equal; a folder gone by damage not listed. **A worker
  fixes them now** in this checkout (d4-fix; logs of the review in `/var/tmp/abfs/logs/review-d4`).
- **S2** (naming other file systems): a worker builds it in the worktree `/var/tmp/abfs/wt-s2`, branch `s2`; the manager merges it.
- **Cloud computer:** at 1f2af8b it runs `scripts/ci.sh` and then many rounds of the damage test, each with another seed; its interim word after six rounds:
  no wrong answer without the damage known, except the named limits. Read the report, also why rounds took 633 s with a limit of 600.
  The owner allows two or three such computers; he was given the text for a second one, which also tries `cloud-setup.sh` on a new machine.
- **Unfinished work** may go to branches `test/TOPIC` on GitHub for the cloud computer (decision 2026-12-24). `main` only after `scripts/ci.sh`.
- **SonarCloud** failed at 1f2af8b on coverage of new code, 53.0% of 80%. The Java glue and one test script are excluded since 4bb3aa6; the rest
  is mostly `trust.rs` and `damage.rs`, whose tests are `#[ignore]`d for want of images: let `scripts/sonar-reports.sh` make images and run them.
- **Waiting for the queue** of heavy jobs, shared by the projects, costs more time than anything else: one queued script per worker, not ten.
- **The debug app is installed** on the tablet (the APK of 990f602).

## Exact next step
1. Accept d4-fix (ci.sh, push), then merge `s2` (ci.sh, push), look at the hosted CI and SonarCloud, give the cloud computer its next job.
2. SonarCloud's coverage (above). Then D5, D12 and D6 of [plan-damage](docs/agents/plan-damage.md), section 0 first; S3, then S4 of
   [plan-goal6](docs/agents/plan-goal6.md) (answers in [decisions](docs/agents/decisions.md), 2026-12-22).
3. Small, open: whether a btree node that arrives wrong once is read again (end of G38); the shared `questions.md`.

## Questions to the owner
None open. Before the languages (English, German, Spanish) or the screen reader are built: tell the owner the approximate lines of code.

## For the owner: told, no answer needed
- Inside a folder another app was given, a link to a folder outside it does not open
  (`SecurityException`), as follows from the decision on links (Q2 = a).
- A move of the upstream pin must redo or drop patch 0010 (G34, android-build.md).
