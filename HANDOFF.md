# HANDOFF

Current state only, at most 60 lines (AGENTS.md section 10). History is in
[docs/agents/devlog.md](docs/agents/devlog.md).

## State
Goals 1 to 5 are met: a normal app reads a bcachefs USB stick on the owner's tablet and shows it to
other apps, read-only. The project runs with a manager and workers ([manager.md](docs/agents/manager.md)).
`main` has D9 and check A since 2026-12-26: all 9 gates and the licences passed here on 10102f5, from which `main` differs by documents only.
Look at GitHub's own checks and SonarCloud for the newest push.

- **On `main`, reviewed and tested:** D1 to D6, D8 and D9 (the notifications; D5: damage told in other apps' lists; D6 and D8: the rescue, a place of its own in the Files app), D12 ("Open unverified files too"), S1 to S6: the app's own
  screens, "Open in the file browser", "Share", the settings file, the warning after a refusal; the page of the
  full report and the new advice; and `scripts/ui-smoke.sh` (S7).
  **The first run on the tablet** (2026-12-25, `scripts/ui-smoke.sh`, the app of 998e6f5): 7 of 11 parts passed, the pictures look right. Two failed by the
  script (corrected), one because Android asked which app opens a disk (corrected), one because the tablet stayed locked. D5 and D8 in the Files app
  have not been looked at on a device. What the app cannot notice is in G38, the screens' limits in G40.
- **D9** has not run on a device. Java: 842 lines before it, 1059 now.
- **Check A** (a key that names a snapshot which does not exist makes a folder damaged and a file unverified) is on `main`, reviewed twice; its limits are in
  G38. Small, left: `check_neighbours` (tests/damage.rs) holds only for images without snapshots, which its comment should say; the extents half of
  `check_stray_in_a_later_leaf` tests nothing on today's images.
- **The damage test, measured in the cloud** with 52 deliberate faults (main 8d029ef): 40 of its 75 parts notice the same 28 faults as all of it, in 15 s with four
  processes instead of 156 s. The quick tests and the other image tests notice 14 more, **10 are noticed by nothing.** The parts must run one process each
  first, as `check_rescue` depends on the parts before it. The full set stays for a release and for a change of the engine.
- **Two cloud computers** (cloud-jobs.md) compile and test. The queue of heavy jobs here is mostly taken by other projects.
- **No app of ours is on the tablet:** the script removed it.

## Exact next step
1. Being done by the first cloud computer: tests for the 10 faults that nothing notices, then the damage test split into parts. Its report, patches in the exchange
   artifact, a review, all gates, `main`.
2. The tablet again (not reached on 2026-12-25: connection refused; the owner was asked for wireless debugging and for a yes to the run), `scripts/ui-smoke.sh` (tablet unlocked, no stick; it has to be unlocked once near the end). Then with the owner: D5, D8 and
   D9 in the Files app with a damaged image or a stick, light and dark (G38).
3. Small, open: the engine's own messages with file paths may reach logcat in release
   builds; whether a btree node that arrives wrong once is read again (end of G38); `report.txt` on the tablet; jni-boundary.md says an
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
