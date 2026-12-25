# HANDOFF

Current state only, at most 60 lines (AGENTS.md section 10). History is in
[docs/agents/devlog.md](docs/agents/devlog.md).

## State
Goals 1 to 5 are met: a normal app reads a bcachefs USB stick on the owner's tablet and shows it to
other apps, read-only. The project runs with a manager and workers ([manager.md](docs/agents/manager.md)).
GitHub's `main`: code of f709bd8, all 9 gates passed (at 68fd84e, the same but for documents). GitHub's own checks and SonarCloud's gate
(98.0% of new code) passed at b2b97db; look at those of the newest push.

- **On `main`, reviewed and tested:** D1 to D4, D6 (the rescue read, used by nobody yet), D12 ("Open unverified files too", a Rust call), S1 to S3.
  What the app cannot notice is in G38. The run with the real stick (2026-12-24) had D1 to D4 and S1.
- **S4** (the first two screens, egui, drawn on the host; the option has its switch there) is on `main`. No Android code shows them yet; the owner has pictures.
- **S5** (the screens in the Android app, `UiView.java`): branch `s5`, worktree `/var/tmp/abfs/wt-s5`, rebased on `main`. All 9 gates passed at 1e626e3
  (GitHub `test/s5-b`; only documents changed since), coverage 90.8% without `jni.rs` and `view/gl.rs`. **Not reviewed yet, never seen on a device.**
- **Two cloud computers** (cloud-jobs.md) compile and test; the second repeats the damage and rescue tests on 8 sets of new images now. The queue of heavy jobs here is mostly taken by other projects.
- **The debug app is installed** on the tablet (the APK of 990f602).

## Exact next step
1. A review of S5 by a fresh worker (Java threads and lost contexts, touches, waiting on the main thread, the fallback, the contract text; `Screen::warn_unverified` has no test), fixes, gates, push.
   Remove the worktree (`wt-s5`) and the `test/` branches that are done.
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
