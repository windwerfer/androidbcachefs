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
- The USB stick through the provider was not tried: that needs the owner (E12).
