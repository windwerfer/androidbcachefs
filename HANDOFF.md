# HANDOFF

Current state only, at most 60 lines (AGENTS.md section 10). History is in
[docs/agents/devlog.md](docs/agents/devlog.md).

## State
Goals 1 to 5 are met: a normal app reads a bcachefs USB stick on the owner's tablet and shows it to
other apps, read-only. The project runs with a manager and workers ([manager.md](docs/agents/manager.md)).
`main` has D9 since 2026-12-25: all 9 gates and the licences passed here on f611fc5, from which `main` differs by documents only.
Look at GitHub's own checks and SonarCloud for the newest push.

- **On `main`, reviewed and tested:** D1 to D6, D8 and D9 (the notifications; D5: damage told in other apps' lists; D6 and D8: the rescue, a place of its own in the Files app), D12 ("Open unverified files too"), S1 to S6: the app's own
  screens, "Open in the file browser", "Share", the settings file, the warning after a refusal; the page of the
  full report and the new advice; and `scripts/ui-smoke.sh` (S7).
  **The first run on the tablet** (2026-12-25, `scripts/ui-smoke.sh`, the app of 998e6f5): 7 of 11 parts passed, the pictures look right. Two failed by the
  script (corrected), one because Android asked which app opens a disk (corrected), one because the tablet stayed locked. D5 and D8 in the Files app
  have not been looked at on a device. What the app cannot notice is in G38, the screens' limits in G40.
- **D9** has not run on a device. Java: 842 lines before it, 1059 now.
- **Check A** (a key that names a snapshot which does not exist makes a folder damaged and a file unverified): branch `check-a`, 10102f5, worktree
  `/var/tmp/abfs/wt-check-a`, everything committed. The review found at bd3b744 that it held back sound files next to a bad node: cured in dfd6a43, with a
  test that fails without the cure (`check_neighbours`), by the worker's devlog; it was stopped before its report. All gates on 10102f5 wait in the queue here since
  2026-12-25 22:50, log `/var/tmp/abfs/logs/ci-check-a-10102f5.log`; last line wanted: "ci: passed: 9 gates, and the licences".
- The first cloud computer measures which parts of the damage test find a fault that no other finds, for a short set (main 8d029ef).
- **Two cloud computers** (cloud-jobs.md) compile and test. The queue of heavy jobs here is mostly taken by other projects.
- **No app of ours is on the tablet:** the script removed it.

## Exact next step
1. Check A: that log (no last line: run `scripts/ci.sh` there again), a short second review of bd3b744..10102f5, rebase on `main`, push, remove the worktree.
2. The tablet again (not reached on 2026-12-25: connection refused; the owner was asked for wireless debugging and for a yes to the run), `scripts/ui-smoke.sh` (tablet unlocked, no stick; it has to be unlocked once near the end). Then with the owner: D5, D8 and
   D9 in the Files app with a damaged image or a stick, light and dark (G38).
3. Small, open: the engine's own messages with file paths may reach logcat in release
   builds; whether a btree node that arrives wrong once is read again (end of G38); `report.txt` on the tablet; jni-boundary.md says an
   `Internal` error is logged with its message, a release build leaves out a panic's text; the gate row of `ui-smoke.sh` for AGENTS.md.
4. The short set of the damage test: decide by the cloud computer's report.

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
