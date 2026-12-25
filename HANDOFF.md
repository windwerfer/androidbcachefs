# HANDOFF

Current state only, at most 60 lines (AGENTS.md section 10). History is in
[docs/agents/devlog.md](docs/agents/devlog.md).

## State
Goals 1 to 5 are met: a normal app reads a bcachefs USB stick on the owner's tablet and shows it to
other apps, read-only. The project runs with a manager and workers ([manager.md](docs/agents/manager.md)).
GitHub's `main`: code of f5367d6, all 9 gates and the licences passed there. Look at GitHub's own checks and SonarCloud for it.

- **On `main`, reviewed and tested:** D1 to D4, D6 (the rescue read, used by nobody yet), D12 ("Open unverified files too"), S1 to S5: the app's own
  screens, also on Android's surface (`UiView.java`). **S5 has never run on a device.** What the app cannot notice is in G38, the screens' limits in G40.
- **S6** (open the file browser, share, the settings file, the warning after a refusal): branch `s6`, worktree `/var/tmp/abfs/wt-s6`, GitHub `test/s6`
  = d9293c5. Reviewed, the findings fixed, clippy and tests passed; its 9 gates run on the second cloud computer.
- **S7** (`scripts/ui-smoke.sh`): being written, branch `s7`, worktree `/var/tmp/abfs/wt-s7` (made before the last commit of `s6`: rebase it).
- **Tests of the screens**: 18 changes of a line that no test noticed; being written, branch `view-tests`, worktree `/var/tmp/abfs/wt-vt`.
- **Two cloud computers** (cloud-jobs.md) compile and test; the first tries the patches on upstream's newest code.
  The queue of heavy jobs here is mostly taken by other projects.
- **The debug app is installed** on the tablet (the APK of 990f602).

## Exact next step
1. S6: its gates, then `main`; remove `wt-s6` and `test/s6`. Then the tests of the screens the same way.
2. S7: a check of the script, its gates; then ask the owner for the first look on the tablet and say what will show up.
   Then D5 of [plan-damage](docs/agents/plan-damage.md) (with the notification after a refusal) and D8, which gives the rescue to the user.
3. Small, open: the title breaks inside the word at text size 2.0; a disk that cannot be opened is told "Copy your files first."; a made-up id with
   a subvolume that does not exist may make a sound disk show damage (read, not tried); the engine's own messages with file paths may reach
   logcat in release builds; whether a btree node that arrives wrong once is read again (end of G38); `report.txt` on the tablet; the damage
   test never takes a key out of the encrypted image (0 cases); jni-boundary.md says an `Internal` error is logged with its message, a release
   build leaves out a panic's text.

## Questions to the owner
1. The text for a file that stays shut with the option too (`UNCHECKED_WARNING`): is it right?
2. A page to read the full report before it is shared? Recommended, as it can hold file names.
3. "Copy your files first.": keep it, or "Copy your files to another disk before you try to repair this one."?
4. The name: "bcachefs reader" (the icon) or "androidbcachefs" (the screens)? Recommended: "bcachefs reader" everywhere.

Before the languages (English, German, Spanish) or the screen reader are built: tell the owner the approximate lines of code.

## For the owner: told, no answer needed
- The Java of the app: 459 lines before S5, 769 with it (`UiView.java` is new), 825 with S6; no Java library.
- Inside a folder another app was given, a link to a folder outside it does not open
  (`SecurityException`), as follows from the decision on links (Q2 = a).
- A move of the upstream pin must redo or drop patch 0010 (G34, android-build.md).
