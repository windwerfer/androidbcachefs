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
- **D4 and the fixes of its review** (1d9f394 to 4c853d3) are on local `main`, with the new gate tools-tests in `scripts/ci.sh` (e426136). The code
  passed the 8 older gates on the cloud computer (aaaea61, the same code); e426136 runs there now. **When it passes: push `main`.**
- **S2** (naming other file systems): branch `s2`, 4213c49, on top of e426136, worktree `/var/tmp/abfs/wt-s2`. Built, reviewed by nobody, being tested.
- **S3** (the log kept in memory, the report): branch `s3`, 83f830d, on aaaea61, worktree `/var/tmp/abfs/wt-s3`. Never compiled so far. It writes the
  report to `report.txt` in debug builds: needs one sentence in `jni-boundary.md`, the owner is asked. After the test: rebase onto `main`.
- **SonarCloud:** branch `sonar`, 0f218ac, on ffff705, worktree `/var/tmp/abfs/wt-sonar`: the coverage counts the tests that need images. Never run.
- **The cloud computer** (cloud-jobs.md) has these jobs in this order, a report after each: test/next (e426136), test/s2-next with its take-out script, test/s3,
  test/sonar, then `mut-cloud.py` (branch test/d4-mut): does each new test of d4-fix fail without its fix. A full run there counts since today.
- **Unfinished work** may go to branches `test/TOPIC` on GitHub for the cloud computer (decision 2026-12-24). `main` only after `scripts/ci.sh`.
- **SonarCloud** failed at 1f2af8b on coverage of new code, 53.0% of 80%. The Java glue and one test script are excluded since 4bb3aa6.
- **Waiting for the queue** of heavy jobs, shared by the projects, costs more time than anything else: one queued script per worker, not ten.
- **The debug app is installed** on the tablet (the APK of 990f602).

## Exact next step
1. Read the cloud computer's reports, push `main`, then review and merge `s2`, `s3` and `sonar` one at a time, each through `scripts/ci.sh`. After each push
   look at the hosted CI and SonarCloud, and give the cloud computer its next job. Remove the worktrees and the `test/` branches that are done.
2. D5, D12 and D6 of [plan-damage](docs/agents/plan-damage.md), section 0 first; S4 of
   [plan-goal6](docs/agents/plan-goal6.md) (answers in [decisions](docs/agents/decisions.md), 2026-12-22).
3. Small, open: a made-up id with a subvolume that does not exist may make a sound disk show damage (read, not tried); the engine's own messages
   with file paths may reach logcat in release builds; whether a btree node that arrives wrong once is read again (end of G38); the shared `questions.md`.

## Questions to the owner
1. May the debug build of the app write its report to a file in its own folder (one sentence in jni-boundary.md)? Recommended: yes.

Before the languages (English, German, Spanish) or the screen reader are built: tell the owner the approximate lines of code.

## For the owner: told, no answer needed
- Inside a folder another app was given, a link to a folder outside it does not open
  (`SecurityException`), as follows from the decision on links (Q2 = a).
- A move of the upstream pin must redo or drop patch 0010 (G34, android-build.md).
