# HANDOFF

Current state only, at most 60 lines (AGENTS.md section 10). History is in
[docs/agents/devlog.md](docs/agents/devlog.md).

## State
Goals 1 to 5 are met: a normal app reads a bcachefs USB stick on the owner's tablet and shows it to
other apps, read-only. The project runs with a manager and workers ([manager.md](docs/agents/manager.md)).
GitHub's `main` has everything up to S3 (code: f9e198e); GitHub's own checks passed at dafa90b; look at those of 94aab3e.

- **The run with the real stick is done** (2026-12-24, all phases passed, [works](docs/works.md#provider-smoke-test)), with D1 to D4, S1 and patches up to
  0021. So S4 of plan-goal6, the first GUI code, may start. Not looked at on the tablet: the text screen, a damaged disk.
- **On `main`, reviewed and tested:** D1 to D4, S1, S2 (other file systems are named), S3 (the log in memory, the report in two forms;
  `report.txt` in debug builds, not tried on the tablet). What the app cannot notice is in G38.
- **D6** (the rescue read): branch `d6`, 4192e77, on f9e198e, worktree `/var/tmp/abfs/wt-d6`. Reviewed, the findings fixed. At 0d137b1 8 of 9 gates passed
  on the cloud computer; its image test stopped at the close of a disk without an index root, after 41 good cases: the test was wrong, fixed in
  4192e77. That runs there now, then its take-out cases. **When its 9 gates pass: rebase onto `main`, gates again, merge.**
- **D12** ("Open unverified files too", a Rust call): branch `d12`, fdd4192, on f9e198e, worktree `/var/tmp/abfs/wt-d12`. 8 of 9 gates passed; the damage test
  fails at `damage.rs:2640` (`check_same_list`, encrypted image only): with the option off a file opened that the test expects to be refused. Find out
  whether the test or the code is wrong before anything else; then its own review. With D6 it conflicts in choices, devlog and gaps.
- **SonarCloud:** 73.9% of 80% coverage of new code at dafa90b, all else ok. Branch `sonar`, 0f218ac, worktree `/var/tmp/abfs/wt-sonar`, counts the tests
  that need images; it runs for the first time now.
- **Two cloud computers** (cloud-jobs.md), a report after each job. The first: test/d6-b and its take-out script. The second, new
  and set up from nothing: test/sonar, then `mut-cloud.py` (branch test/d4-mut).
- **Rebased code** can fail though git sees no conflict (S3 with S2: a moved test helper): compile it before saying it is ready.
- **The queue** of heavy jobs here is mostly taken by other projects: workers write, the cloud computers test.
- **The debug app is installed** on the tablet (the APK of 990f602).

## Exact next step
1. Read the cloud computers' reports; merge `sonar`, `d6`, `d12`, one at a time, each reviewed and through all 9 gates at the commit that is pushed.
   After each push look at GitHub's checks and SonarCloud. Remove the worktrees and the `test/` branches that are done.
2. D5 of [plan-damage](docs/agents/plan-damage.md), section 0 first, then D8; S4 of
   [plan-goal6](docs/agents/plan-goal6.md) (answers in [decisions](docs/agents/decisions.md), 2026-12-22).
3. Small, open: a made-up id with a subvolume that does not exist may make a sound disk show damage (read, not tried); the engine's own messages
   with file paths may reach logcat in release builds; whether a btree node that arrives wrong once is read again (end of G38); the shared `questions.md`.

## Questions to the owner
1. Before a screen offers "Open unverified files too": documents-provider.md, *Failure*, says a file that cannot be trusted is always refused; it
   needs a sentence on the option. Recommended: yes, as the option is the owner's own decision (2026-12-23).

Before the languages (English, German, Spanish) or the screen reader are built: tell the owner the approximate lines of code.

## For the owner: told, no answer needed
- Inside a folder another app was given, a link to a folder outside it does not open
  (`SecurityException`), as follows from the decision on links (Q2 = a).
- A move of the upstream pin must redo or drop patch 0010 (G34, android-build.md).
