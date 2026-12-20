# HANDOFF

Current state only, at most 60 lines (AGENTS.md section 10). History is in
[docs/agents/devlog.md](docs/agents/devlog.md).

## State: session g5-s9b-selfcheck (stopped by the usage-limit watchdog, mid-work)
Brief: plan-goal5 S9 option A (owner decision 2026-12-20, Thomas chose A from the previous
HANDOFF): a debug-only in-app provider self-check, wired into `scripts/usb-provider-smoke.sh`.

- **Committed this session:** only this HANDOFF and the devlog line. Nothing else; HEAD before
  was d4bbf81.
- **Uncommitted, half-done (not built, not linted, never run):**
  - `tools/app/src/debug/java/org/androidbcachefs/ProviderCheck.java` (new): through the app's own
    `ContentResolver`, it checks that the root is listed (root flags recorded), walks every child,
    reads every file with `openFileDescriptor("r")` (the proxy fd), and hashes it with SHA-256. It
    compares the bytes read with `_size`, ORs the document flags, and tries modes w, wt, wa, rw and
    rwt on the first file. It writes `files/selfcheck.manifest` (tree-manifest format, sorted by
    UTF-8 bytes) and `files/selfcheck.result` (key TAB value lines), each through a `.tmp` file
    then a rename. At the end it logs `abfs` `selfcheck ROOT: done: ok, N entries` or, as E/,
    `...: failed: ...`.
  - `DebugImageActivity.java`: the extra `check` (a root id) runs `ProviderCheck` on its own
    thread `abfs-check`. The `image` path is unchanged.
  - `scripts/android-build.sh`: `CHECK_CLASS=org.androidbcachefs.ProviderCheck` must be in the
    debug APK's dex and must not be in the release dex.
  - `scripts/usb-provider-smoke.sh` has been rewritten:
    - `provider_view` turns the EXPECT manifest into what the provider shows (a symlink as its
      target file; absolute or escaping links are dropped; a link to a directory fails). This was
      tested by hand on smoke.manifest and a synthetic case, and it works.
    - `run_check` runs `am start -W --activity-multiple-task ... --es check ROOT`.
      `--activity-multiple-task` is there because with the image phase's own start of the same
      component, Android would otherwise just bring the task to the front. It waits for the log
      line, then pulls both files with `exec-out run-as` to `$OUT.<phase>.*`.
    - `check_provider` wants status ok, root flags 2, document flags 0, mode w tried, and every
      mode `refused<TAB>java.lang.UnsupportedOperationException: `. It also wants the manifest
      diff to be empty.
    - `look_by_hand` (Files-app confirm) runs only with a TTY. Unplug runs the check again and
      wants `failed` with ROOT_ID absent from `roots`.
    - The exit-3 INCOMPLETE path, `ask_provider` and `AUTHORITY` were removed.
- **Not done:** `scripts/android-build.sh` was started but did not finish (it stopped at the SDK
  platform-tools licence step, log `/var/tmp/abfs/logs/android-build-s9b.log`). Not done either:
  shellcheck/lint, install, the tablet run, the docs (decisions.md entry for option A, probes/provider.md,
  works.md, android-build.md's debug-image paragraph, jni-boundary/code-quality note that debug
  Java hashes), and the commits.

## Exact next step
1. Review the uncommitted diff (`git diff; cat tools/app/src/debug/java/org/androidbcachefs/ProviderCheck.java`).
2. `scripts/lint.sh`. Then run `scripts/android-build.sh > /var/tmp/abfs/logs/android-build-s9b.log 2>&1`
   in the background. Fix any Android lint findings. If the platform-tools licence warning
   blocks, look into it (it was not investigated).
3. Commit in this order: Java and android-build.sh; then the script; then the decisions.md entry
   (owner, 2026-12-20, option A: debug-only Java hashing, an exception to code-quality rule 8 for
   debug code).
4. Tablet (authorized in the brief): `unset ADB_SERVER_SOCKET`; then
   `adb -s 192.168.201.174:5555 install -r /var/tmp/abfs/build/app/gradle/outputs/apk/debug/abfs-app-debug.apk`;
   copy the APK to `/workspaces/winbcachefs/abfs-app-debug.apk`; then
   `ADB=$HOME/.local/android/platform-tools/adb scripts/usb-provider-smoke.sh --phase image --no-install --serial 192.168.201.174:5555`
   (exit 0 wanted). Run no interactive USB phases.
5. Docs: probes/provider.md, works.md, devlog, this file. Then ci.sh (log
   `/var/tmp/abfs/logs/ci-g5-s9b-selfcheck.log`) and docs-check. Do not tick ROADMAP goal 5.

## For the owner
- Java (E8): this session adds a debug-only file, `ProviderCheck.java` (about 230 lines). Main is
  unchanged. Still open from before: block-source.md layer 5 needs a USB sentence; AGENTS.md
  section 3 has no rows for `usb-smoke.sh` and `usb-provider-smoke.sh`; "no Java gates yet" is stale.
- The installed APK on the tablet is still the one from 9a032eb (sha256 `8baacb5b…1d35a`). It has
  no self-check yet.
