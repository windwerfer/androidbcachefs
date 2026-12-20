# Probe: the app's DocumentsProvider from adb's shell on a real tablet (plan-goal5 3.2, S9)

Question: can adb's shell check the app's provider, which is guarded by `MANAGE_DOCUMENTS`, with
`content query` and `content read` (the way plan-goal5 S9 meant to)? And does the debug image root
(decision E11) open on the tablet? **The image root opens. The shell is refused: it does not hold
`MANAGE_DOCUMENTS`, and `run-as` gives no way round it. Neither the provider's rows nor its reads can
be checked from the shell.**

- Device: Lenovo TB336FU, Android 16 (API 36), adb over Wi-Fi (`192.168.201.174:5555`)
- Date: 2026-12-20, 10:06:40Z (the scripted run)
- Code: 9a032eb. The debug APK built by `scripts/android-build.sh` (sha256 `8baacb5b…1d35a`), installed
  with `adb install -r` over Wi-Fi (11 MB, `Success`)

## Commands
```
scripts/usb-provider-smoke.sh --phase image --no-install --serial 192.168.201.174:5555   # exit 3
adb shell content query --uri content://com.android.externalstorage.documents/root      # by hand, for comparison
adb shell dumpsys package permission android.permission.MANAGE_DOCUMENTS
adb shell run-as org.androidbcachefs content query --uri content://org.androidbcachefs.documents/root
adb shell content read --uri content://org.androidbcachefs.documents/document/<root id>:1:4096
```
Log: `/var/tmp/abfs/logs/usb-provider-smoke-image.log`.

## Results
- **The image root:** `smoke.img` pushed with `run-as` (sha256 as on the host). `am start` of
  `DebugImageActivity`, which needs `android.permission.DUMP`, worked from the shell (`Status: ok`,
  cold start in 721 ms). The engine opened the image `nochanges,read_only` and the app logged
  `image:smoke.img: opened, root 8a3c1e52-6b0d-4c3f-9f1e-0123456789ab`. The app had the same pid
  10 s later and nothing in the crash buffer. At the end the script stopped the app and removed the image.
- **`content query` on the roots URI**, from the shell (uid 2000):
  ```
  Error while accessing provider:org.androidbcachefs.documents
  java.lang.NullPointerException: Attempt to invoke virtual method 'boolean java.lang.String.contains(java.lang.CharSequence)' on a null object reference
    at android.app.IActivityManager$Stub$Proxy.getContentProviderExternal(IActivityManager.java:8332)
  Caused by: android.os.RemoteException: Remote stack trace:
    at com.android.server.am.ContentProviderHelper.checkContentProviderPermission(ContentProviderHelper.java:1663)
  ```
  The system's own `com.android.externalstorage.documents`, which is also guarded by
  `MANAGE_DOCUMENTS`, fails with exactly the same exception. So this is the system's permission denial,
  which throws an NPE while it builds its message, and not a fault of our provider.
  `MANAGE_DOCUMENTS` is `prot=signature|role`: the shell does not hold it and `pm grant` cannot give it.
- **`content read`** on a document URI: the same exception.
- **Through `run-as`**, as the app's own uid (10351), which may use its own provider:
  `SecurityException: Permission Denial: ... getContentProviderExternal() ... requires
  android.permission.ACCESS_CONTENT_PROVIDERS_EXTERNALLY`. The shell holds that permission and the app
  does not.

## What it means
Over adb, a root shows up only in the app's log (9a032eb added the open and close lines). The root
listing, the walk, each file's bytes against the manifest and the refusal of mode `"w"` cannot be
checked from the shell. Some code inside the app's own uid would have to do it, or a person in the
system file picker (plan-goal5 3.2's fallback). That is HANDOFF's NEED_MANAGER. Also seen: a
`DocumentsProvider` must be guarded by `MANAGE_DOCUMENTS` (Android checks this when it attaches the
provider; recalled, not tested here), so a debug build cannot relax the guard.

## Limits
- One tablet and one Android version. Earlier Android versions were not tried.
- `uiautomator` could not read the activity's status text: the owner's apps were in front.
- The USB stick through the provider was not tried in this run: see the 12:27:46Z run below.

## 2026-12-20, 12:03:25Z: the in-app self-check (option A) and tree URIs

Code: 72f35f5 (`FLAG_SUPPORTS_IS_CHILD`, `isChildDocument`, the self-check's tree checks), built by
`scripts/android-build.sh`; debug APK sha256 `e98e40824686d4f4e2241026935c30e1b0637215868cb3d750d4e81a5f5a5c23`,
installed with `adb install -r` over Wi-Fi (the first try, 12:01:24Z, failed with an empty message;
the second said `Success`; the installed `base.apk` has the same sha256).
Command: `scripts/usb-provider-smoke.sh --phase image --no-install --serial 192.168.201.174:5555`,
**exit 0**.

- The image root opened as before (cold start 1010 ms). `DebugImageActivity --es check ROOT`
  started warm (152 ms) and logged `selfcheck 8a3c1e52-6b0d-4c3f-9f1e-0123456789ab: done: ok, 14 entries`.
- **The app's own uid may use its own provider:** the `ContentResolver` queries worked although the
  provider is guarded by `MANAGE_DOCUMENTS`.
- Result: `root flags 18`; `document flags 0`; modes `w`, `wt`, `wa`, `rw`, `rwt` each
  `refused  java.lang.UnsupportedOperationException: Unsupported: mode "…": documents open
  read-only, mode "r" only`; `tree documents 14` of `entries 14`; the document `empty` asked
  through the tree of `lost+found`: `java.lang.SecurityException: Document …:1:2147483656 is not a
  descendant of …:1:2147483648`, thrown by `DocumentsProvider`'s own tree check after
  `isChildDocument` said false.
- The pulled manifest equals `smoke.manifest` as the provider shows it (14 lines).
- Teardown: the check's files removed, the app stopped, `smoke.img` removed, the app left installed.

Not tried in this run: the system picker's `ACTION_OPEN_DOCUMENT_TREE` itself (needs a person), and
the USB stick through the provider (the next run).

## 2026-12-20, 12:27:46Z: the owner's USB stick through the provider (`--phase both`)

The owner present, with the stick of decision E12. Command:
`scripts/usb-provider-smoke.sh --phase both --no-install --serial 192.168.201.174:5555`, **exit 0**
(`passed`). The script printed fb49daa; the run had the one-line `wait_log ... errors-too` fix,
committed after it unchanged as a478187. The installed debug APK was the one of 12:03Z (72f35f5).
Log: `/var/tmp/abfs/logs/usb-provider-smoke.log`.

- **Walk:** `MainActivity` cold start 692 ms; the owner tapped "Allow". The app claimed interface 0
  (bulk IN 0x82, OUT 0x01) of `Generic Flash Disk 8.07`, 122880000 blocks of 512 bytes, LUN 0 of 1;
  the engine opened it `nochanges,read_only` (clean shutdown, journal seq 106) and the app logged
  `usb:/dev/bus/usb/001/002: opened, root c5a61100-5a29-47fa-8a2a-922d9f9ed156`.
- **Self-check** (warm start 186 ms): `done: ok, 15 entries`; title `abfs-usb-stick`; root flags 18;
  document flags 0; modes `w`, `wt`, `wa`, `rw`, `rwt` refused with `UnsupportedOperationException`;
  `tree documents 15` of 15; `empty` through the tree of `lost+found` refused with
  `SecurityException` ("is not a descendant of"). The pulled manifest equals `usb-stick.manifest`
  as the provider shows it (15 entries).
- **Unplug:** 30 s from the prompt to `root c5a61100-…: closed`; the interface release got `ENODEV`
  (expected). A second self-check: `root … not listed; roots:` (empty), so the root is gone.
- Teardown: the check's files removed, the app left installed.

**By hand, the owner (2026-12-20, observation, not scripted):** in Total Commander, through the
system's document picker, the stick's root was browsed and files read; after an unplug and a
replug the root came back and could be browsed again.

Not tried: other file managers, other sticks, other Android versions.
