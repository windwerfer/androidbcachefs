# HANDOFF

Current state only, at most 60 lines (AGENTS.md section 10). History is in
[docs/agents/devlog.md](docs/agents/devlog.md).

## State
Goals 1 to 5 are met: a normal app reads a bcachefs USB stick on the owner's tablet and shows it to
other apps, read-only. The project runs with a manager and workers ([manager.md](docs/agents/manager.md)).
GitHub's `main`: all 9 gates and the licences passed at the rescue (D8, 564c6e8 with one lint fix), coverage 93.1% without `jni.rs` and
`view/gl.rs`. Look at GitHub's own checks and SonarCloud for the newest push.

- **On `main`, reviewed and tested:** D1 to D6 and D8 (D5: damage told in other apps' lists; D6 and D8: the rescue, a place of its own in the Files app), D12 ("Open unverified files too"), S1 to S6: the app's own
  screens, "Open in the file browser", "Share", the settings file, the warning after a refusal; the page of the
  full report and the new advice; and `scripts/ui-smoke.sh` (S7).
  **The first run on the tablet** (2026-12-25, `scripts/ui-smoke.sh`, the app of 998e6f5): 7 of 11 parts passed, the pictures look right. Two failed by the
  script (corrected), one because Android asked which app opens a disk (corrected on `d9`), one because the tablet stayed locked. D5 and D8 in the Files app
  have not been looked at on a device. What the app cannot notice is in G38, the screens' limits in G40.
- **D9, the notifications:** branch `d9` (GitHub `test/d9`, d0f638a, on `main`), worktree `/var/tmp/abfs/wt-d9`. Reviewed, cured; at 3175bd7 all 9 gates and the
  licences passed, coverage 92.9%. After that came one small Java change (a disk opens in the system's file browser). The second cloud computer builds that and
  reports which deliberate faults no test noticed; known so far: `view.rs` `action` (that it was asked is not kept), `api.rs` `notices_answered`, a path in the
  text of the disk's notification (`notices.rs` `lines`). Java: 842 lines before, about 1060 with it.
- **Two cloud computers** (cloud-jobs.md) compile and test. The queue of heavy jobs here is mostly taken by other projects.
- **No app of ours is on the tablet:** the script removed it.

## Exact next step
1. D9: tests for those three, the report of the second cloud computer, `main` (then `ci.sh` in the cloud for the last step, and push), `scripts/android-build.sh` here.
2. The tablet again: tell the owner, `scripts/ui-smoke.sh` (tablet unlocked, no stick; it has to be unlocked once near the end). Then with the owner: D5, D8 and
   D9 in the Files app with a damaged image or a stick, light and dark (G38).
3. Small, open: the engine's own messages with file paths may reach logcat in release
   builds; whether a btree node that arrives wrong once is read again (end of G38); `report.txt` on the tablet; a check worth
   having: an entry that names a snapshot that does not exist (finds a file missing from a disk changed before its checksum was made; needs an image with
   snapshots first); jni-boundary.md says an
   `Internal` error is logged with its message, a release build leaves out a panic's text; the gate row of `ui-smoke.sh` for AGENTS.md.

## Questions to the owner
1. The name: "bcachefs reader" (the icon) or "androidbcachefs" (the screens)? Recommended: "bcachefs reader" everywhere.
2. The texts of D5 and D8 (`tools/ui/src/texts.rs`): are they right?
3. D9: no notification for a stick we cannot read (the decision of 2026-12-22 wants one)? The one for a refused file without a sound? Recommended: yes to both.

Before the languages (English, German, Spanish) or the screen reader are built: tell the owner the approximate lines of code.

## For the owner: told, no answer needed
- The Java of the app: 459 lines before S5, 769 with it (`UiView.java` is new), 825 with S6, 842 with D5; no Java library.
- Inside a folder another app was given, a link to a folder outside it does not open
  (`SecurityException`), as follows from the decision on links (Q2 = a).
- A move of the upstream pin must redo or drop patch 0010 (G34, android-build.md).
