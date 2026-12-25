# HANDOFF

Current state only, at most 60 lines (AGENTS.md section 10). History is in
[docs/agents/devlog.md](docs/agents/devlog.md).

## State
Goals 1 to 5 are met: a normal app reads a bcachefs USB stick on the owner's tablet and shows it to
other apps, read-only. The project runs with a manager and workers ([manager.md](docs/agents/manager.md)).
GitHub's `main`: all 9 gates and the licences passed at 447d594 (the same but for documents and one line of `cloud-setup.sh`). Look at GitHub's own checks
and SonarCloud for the newest push.

- **On `main`, reviewed and tested:** D1 to D4, D6 (the rescue read, used by nobody yet), D12 ("Open unverified files too"), S1 to S6: the app's own
  screens, "Open in the file browser", "Share", the settings file, the warning after a refusal; and `scripts/ui-smoke.sh` (S7).
  **S5 to S7 have never run on a device.** What the app cannot notice is in G38, the screens' limits in G40.
- **D5** (damage told in other apps' lists): branch `d5`, worktree `/var/tmp/abfs/wt-d5`, GitHub `test/d5` = 45e8b1d. Reviewed, the findings fixed;
  the first cloud computer compiles and tests it, then runs its gates. It is on 447d594: rebase it (documents only).
- **Two cloud computers** (cloud-jobs.md) compile and test. Tried there: the patches fit upstream's newest code (the notes on the engine are in the shared folder).
  The queue of heavy jobs here is mostly taken by other projects.
- **The debug app on the tablet** is still the APK of 990f602.

## Exact next step
1. S7 on the tablet: `scripts/android-build.sh` here, then **ask the owner** (what will show up: the head of `scripts/ui-smoke.sh`; it removes the
   installed app, needs no stick, and the tablet unlocked). Look at the pictures.
2. D5: its tests and gates, then `main`; remove `wt-d5` and `test/d5`.
3. The decisions of 2026-12-25: the page of the full report, the new advice (`tools/ui/src/texts.rs`). Then D8 (the rescue for the user), D9 (the
   notifications and their service, also after a refusal).
4. Small, open: the title breaks inside the word at text size 2.0; the engine's own messages with file paths may reach logcat in release
   builds; whether a btree node that arrives wrong once is read again (end of G38); `report.txt` on the tablet; the damage test takes no key
   out of the encrypted image (the second cloud computer has a tried change for `tests/nodes/mod.rs`, +83 lines); jni-boundary.md says an
   `Internal` error is logged with its message, a release build leaves out a panic's text; the gate row of `ui-smoke.sh` for AGENTS.md.

## Questions to the owner
1. The name: "bcachefs reader" (the icon) or "androidbcachefs" (the screens)? Recommended: "bcachefs reader" everywhere.
2. The texts of D5 (`tools/ui/src/texts.rs` on `d5`), once it has run.

Before the languages (English, German, Spanish) or the screen reader are built: tell the owner the approximate lines of code.

## For the owner: told, no answer needed
- The Java of the app: 459 lines before S5, 769 with it (`UiView.java` is new), 825 with S6, 842 with D5; no Java library.
- Inside a folder another app was given, a link to a folder outside it does not open
  (`SecurityException`), as follows from the decision on links (Q2 = a).
- A move of the upstream pin must redo or drop patch 0010 (G34, android-build.md).
