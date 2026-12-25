# HANDOFF

Current state only, at most 60 lines (AGENTS.md section 10). History is in
[docs/agents/devlog.md](docs/agents/devlog.md).

## State
Goals 1 to 5 are met: a normal app reads a bcachefs USB stick on the owner's tablet and shows it to
other apps, read-only. The project runs with a manager and workers ([manager.md](docs/agents/manager.md)).
GitHub's `main`: code of b2b97db, all 9 gates, GitHub's own checks and SonarCloud's gate passed (98.0% of new code).

- **On `main`, reviewed and tested:** D1 to D4, D6 (the rescue read, used by nobody yet), D12 ("Open unverified files too", a Rust call), S1 to S3.
  What the app cannot notice is in G38. The run with the real stick (2026-12-24) had D1 to D4 and S1.
- **S4** (the first two screens, egui, drawn on the host): branch `s4c`, GitHub `test/s4c`, 68fd84e, worktree `/var/tmp/abfs/wt-s4`; with a small
  fix of the rescue's sums (`d12-missing`). Reviewed, the findings fixed. Its 9 gates run on the first cloud computer. The owner has pictures.
- **S5** (the screens in the Android app, `UiView.java`): branch `s5`, GitHub `test/s5-b`, 1e626e3, on S4, worktree `/var/tmp/abfs/wt-s5`. Android build,
  lint and unit tests passed, its 9 gates run on the second cloud computer. **Not reviewed yet, never seen on a device.**
- **Two cloud computers** (cloud-jobs.md) compile and test; the queue of heavy jobs here is mostly taken by other projects.
- **The debug app is installed** on the tablet (the APK of 990f602).

## Exact next step
1. Read the cloud computers' reports. `s4c` passed: rebase it over the documents on `main`, push. Then a review of S5 by a fresh worker, fixes, gates, push.
   Remove the worktrees (`wt-s4`, `wt-s5`, `wt-d12m`) and the `test/` branches that are done.
2. S6 (open the file browser, share, the settings file; jni-boundary.md is at its line limit), then S7, the first look on the tablet.
   Then D5 of [plan-damage](docs/agents/plan-damage.md), and D8, which gives the rescue to the user.
3. Small, open: the title breaks inside the word at text size 2.0; a disk that cannot be opened is told "Copy your files first."; a made-up id with
   a subvolume that does not exist may make a sound disk show damage (read, not tried); the engine's own messages with file paths may reach
   logcat in release builds; whether a btree node that arrives wrong once is read again (end of G38); `report.txt` on the tablet.

## Questions to the owner
1. The text for a file that stays shut with the option too (`UNCHECKED_WARNING`): is it right?
2. A page to read the full report before it is shared? Recommended, as it can hold file names.
3. "Copy your files first.": keep it, or "Copy your files to another disk before you try to repair this one."?

Before the languages (English, German, Spanish) or the screen reader are built: tell the owner the approximate lines of code.

## For the owner: told, no answer needed
- The Java of the app grows by 255 lines with S5, 459 to 714 (`UiView.java` is new); no Java library.
- Inside a folder another app was given, a link to a folder outside it does not open
  (`SecurityException`), as follows from the decision on links (Q2 = a).
- A move of the upstream pin must redo or drop patch 0010 (G34, android-build.md).
