# HANDOFF

Current state only, at most 60 lines (AGENTS.md section 10). History is in
[docs/agents/devlog.md](docs/agents/devlog.md).

## State
Goals 1 to 5 are met: a normal app reads a bcachefs USB stick on the owner's tablet and shows it to
other apps, read-only. The project runs with a manager and workers ([manager.md](docs/agents/manager.md)).
GitHub's `main`: all 9 gates and the licences passed at 8ff7ab4 (the report page); GitHub's own checks and SonarCloud were green at 2438c42.

- **On `main`, reviewed and tested:** D1 to D6 (D5: damage told in other apps' lists; D6: the rescue read, used by nobody yet), D12 ("Open unverified files too"), S1 to S6: the app's own
  screens, "Open in the file browser", "Share", the settings file, the warning after a refusal; the page of the
  full report and the new advice; and `scripts/ui-smoke.sh` (S7).
  **S5 to S7, D5 and the report page have never run on a device.** What the app cannot notice is in G38, the screens' limits in G40.
- **D8, the rescue for the user:** branch `d8-screens` (GitHub `test/d8-screens`), worktree `/var/tmp/abfs/wt-d8s`, with its screens, reviewed twice;
  the first cloud computer builds and tests 0900f55. Then its corrections as a commit, all 9 gates, `main`.
- **The damage test's keys of the encrypted image:** tried and passed 7 times on the first cloud computer; its diff against 2438c42 is still to be committed.
- **Two cloud computers** (cloud-jobs.md) compile and test. The queue of heavy jobs here is mostly taken by other projects.
- **The debug app on the tablet** is still the APK of 990f602.

## Exact next step
1. S7 on the tablet: `scripts/android-build.sh` here, then **ask the owner** (what will show up: the head of `scripts/ui-smoke.sh`; it removes the
   installed app, needs no stick, and the tablet unlocked). Look at the pictures.
2. D5 on the tablet: the lines in the Files app, light and dark, whether an open folder follows by itself (G38).
3. D8 to `main`, then D9 (the notifications and their service, also after a refusal; needs the permission for notifications from Android 13 on).
4. Small, open: the engine's own messages with file paths may reach logcat in release
   builds; whether a btree node that arrives wrong once is read again (end of G38); `report.txt` on the tablet; the damage test takes no key
   out of the encrypted image (the second cloud computer has a tried change for `tests/nodes/mod.rs`, +83 lines); jni-boundary.md says an
   `Internal` error is logged with its message, a release build leaves out a panic's text; the gate row of `ui-smoke.sh` for AGENTS.md.

## Questions to the owner
1. The name: "bcachefs reader" (the icon) or "androidbcachefs" (the screens)? Recommended: "bcachefs reader" everywhere.
2. The texts of D5 and D8 (`tools/ui/src/texts.rs`): are they right?

Before the languages (English, German, Spanish) or the screen reader are built: tell the owner the approximate lines of code.

## For the owner: told, no answer needed
- The Java of the app: 459 lines before S5, 769 with it (`UiView.java` is new), 825 with S6, 842 with D5; no Java library.
- Inside a folder another app was given, a link to a folder outside it does not open
  (`SecurityException`), as follows from the decision on links (Q2 = a).
- A move of the upstream pin must redo or drop patch 0010 (G34, android-build.md).
