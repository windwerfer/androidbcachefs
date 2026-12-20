# HANDOFF

Current state only, at most 60 lines (AGENTS.md section 10). History is in
[docs/agents/devlog.md](docs/agents/devlog.md).

## For the manager (NEED_MANAGER)
- **S9 cannot check the provider from adb's shell** (Android 16, measured 2026-12-20,
  [probes/provider.md](docs/probes/provider.md)): `content query` and `content read` give
  `Error while accessing provider` (an NPE in `checkContentProviderPermission`, exactly as for the
  system's `externalstorage.documents`). The shell lacks `MANAGE_DOCUMENTS` (`signature|role`), and
  `run-as` lacks `ACCESS_CONTENT_PROVIDERS_EXTERNALLY`. So the walk, each file hashed against the
  manifest and the refusal of mode `"w"` cannot run as plan S9 says. Options:
  - **A (recommended):** a debug-only check inside the app's own uid: `DebugImageActivity` (DUMP)
    with an extra walks the provider through its own `ContentResolver` (roots, children,
    `openFileDescriptor` `"r"` through the proxy descriptor, `"w"` tried), writes a manifest in
    tree-manifest format to `files/`, and the script compares it. This works for the image and for
    the stick, because the process that holds the root runs the check. Cost: debug-only Java beyond
    E8's "every method one call into Rust" (hashing in Java, or a debug-only JNI call: jni-boundary
    *Debug-only*). This is an owner decision.
  - B: an `Instrumentation` in the debug APK (`am instrument -w`, output straight to adb). It
    restarts the process, so the stick's root is lost and has to be reopened inside; more Java.
  - C: the system file picker by hand only (plan 3.2's fallback; what the script does now with a
    terminal). S9's per-file sha256 gate becomes the owner's observation: a plan change.
- Still open from before: block-source.md layer 5 needs a USB sentence (usbfs fd open for writing);
  AGENTS.md section 3 has no rows for `usb-smoke.sh` and `usb-provider-smoke.sh`, and its "no Java
  gates yet" and code-quality *Gates* are stale (Android lint runs since ced1606).

## For the owner
- **Your USB stick run, now** (the debug APK at 9a032eb, sha256 `8baacb5b…1d35a`, is installed
  over Wi-Fi and is also at `/workspaces/winbcachefs/abfs-app-debug.apk`; `--no-install` works as
  it is). From a terminal, so the script can ask you:
  `unset ADB_SERVER_SOCKET; ADB=$HOME/.local/android/platform-tools/adb scripts/usb-provider-smoke.sh --no-install --serial 192.168.201.174:5555 --phase both`
  Plug the stick in and tap "Allow". The script waits for `usb:...: opened, root ...` in the app's
  log. Then it asks you to check in the Files app that "abfs-usb-test" is listed, that its folders
  open and that `hello.txt` shows its text. After that, pull the stick: the script waits for
  `root ...: closed` and asks whether the root is gone. Exit 0: passed; 1: failed; 3: nobody
  checked by hand. The walk and unplug phases have never run. Log
  `/var/tmp/abfs/logs/usb-provider-smoke.log`.
- Java (E8) unchanged: main 4 files, 434 lines; debug 1, 35. Open: Linux constants (choices
  2026-12-19); G9; 45; D3; minSdk; AGP Kotlin plugin; crash without the library; B11; passphrase bug; G15; G2.

## State: session g5-s9-e2e (stopped at NEED_MANAGER, tree green)
- **Done:** the app logs each root's open and close (9a032eb); `scripts/usb-provider-smoke.sh`
  with phases image, walk, unplug, both, and `probes/provider.md`, works.md, android-build.md,
  plan 3.2 (af98d64).
- **Ran on the tablet (TB336FU, Android 16), 2026-12-20 10:06:40Z:** `install -r` of the debug APK
  over Wi-Fi: `Success`. `usb-provider-smoke.sh --phase image --no-install`: exit 3
  (INCOMPLETE). The image was pushed with a matching sha256. `DebugImageActivity` started from the
  shell (DUMP ok, cold start 721 ms), the engine opened the image `nochanges,read_only`, the app
  logged root `8a3c1e52-…`, kept its pid 10 s, no crash. The provider query was refused, as above.
  At the end the app was stopped and the image removed; the app is left installed. Gates:
  ci.sh on af98d64 "passed: 7 gates" (`/var/tmp/abfs/logs/ci-g5-s9-e2e.log`), docs-check ok.
- **Not done:** ROADMAP goal 5 (waits for S9); documents-provider.md *Checks* unchanged (still
  true). **Uncommitted:** nothing (only `tools/target/`, not ours).

## Exact next step
1. Owner: the USB stick run above (by hand in the picker).
2. Manager/owner: choose A, B or C. With A, the next session adds the in-app check to
   `DebugImageActivity`, gives `usb-provider-smoke.sh` its manifest comparison and the `"w"` check,
   and reruns `--phase image`.
