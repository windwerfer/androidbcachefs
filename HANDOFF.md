# HANDOFF

Current state only, at most 60 lines (AGENTS.md section 10). History is in
[docs/agents/devlog.md](docs/agents/devlog.md).

## State: session g5-s9c-finish (done)
Brief: finish S9 option A; `FLAG_SUPPORTS_IS_CHILD` + `isChildDocument` (owner, 2026-12-20).

- **Committed:** 711a164 (debug-only `ProviderCheck` + `DebugImageActivity --es check`), 8f7b2dd
  (`usb-provider-smoke.sh` uses the self-check), 472b6dc (decisions.md: option A; IS_CHILD),
  72f35f5 (root flags 18, `Provider.isChildDocument` -> Rust `isChild`; tree-URI checks in the
  self-check; both contracts), then the docs commit (probe, works, android-build, G33, pitfall).
- **`isChildDocument`:** true for the document itself or anything below it, by the directories
  each document was listed in since the open (no disk read; hard links below each; a loop ends);
  false for foreign ids, other/closed/gone/locked volumes, unlisted documents, any failure.
- **Tablet** (TB336FU, Android 16, Wi-Fi, 12:03:25Z):
  `scripts/usb-provider-smoke.sh --phase image --no-install --serial 192.168.201.174:5555`
  **exit 0**: root flags 18; 14 entries walked and read, manifest equal to `smoke.manifest`;
  document flags 0; w/wt/wa/rw/rwt refused (`UnsupportedOperationException`); 14/14 documents
  through the root's tree URI; one outside `lost+found`'s tree refused by Android
  (`SecurityException: ... is not a descendant of ...`). Teardown clean.
- **APK on the tablet and at `/workspaces/winbcachefs/abfs-app-debug.apk`:** the debug APK of
  72f35f5, sha256 `e98e40824686d4f4e2241026935c30e1b0637215868cb3d750d4e81a5f5a5c23` (21 MB,
  half of it dead space: pitfalls). The first `install -r` failed with an empty message; the
  second said `Success` (recorded, probes/provider.md).
- **Gates:** abfs-app unit tests (16) and the image test; `scripts/lint.sh`;
  `scripts/android-build.sh` (Android lint: no issues); the platform-tools licence warning is
  harmless (android-build.md already says so); `scripts/ci.sh` on 72f35f5 "passed: 7 gates"
  (log `/var/tmp/abfs/logs/ci-g5-s9c-finish.log`), its rebuild the same APK sha256; docs-check ok.
- ROADMAP goal 5 **not** ticked: waits for the owner's USB stick run.

## Exact next step (the owner)
1. Re-plug the stick and tap "Allow" (the reinstall stopped the app). In Total Commander, add a
   location: the system picker (`ACTION_OPEN_DOCUMENT_TREE`) should now list the bcachefs root;
   pick it and browse.
2. In a terminal (for the Files-app confirmations), from the repo:
   ```
   unset ADB_SERVER_SOCKET
   ADB=$HOME/.local/android/platform-tools/adb scripts/usb-provider-smoke.sh \
     --phase both --no-install --serial 192.168.201.174:5555
   ```
   Wants exit 0 (EXPECT defaults to `/var/tmp/abfs/images/usb-stick/usb-stick.manifest`).
3. Then a session records the run (probes, works) and ticks goal 5 if it passed.

## For the owner
- Java (E8): debug-only `ProviderCheck.java` is 312 lines (debug APK only, checked by
  android-build.sh); main `Provider.java` grew by 10 lines (`isChildDocument`, one native call).
- New gap G33: a symlink to a directory is listed as a folder but does not open (read in the
  code, not run; no test tree has one). Worth fixing before the MVP if sticks have such links.
- Still open from before: block-source.md layer 5 needs a USB sentence; AGENTS.md section 3 has
  no rows for `usb-smoke.sh` and `usb-provider-smoke.sh`; "no Java gates yet" is stale.
