# Building the Android layer

How the Android side is built today: the smoke-test app of roadmap goal 3 and the app of goal 5
(`tools/app`, plan-goal5 S8). No Android Studio, no
SDK manager, nothing installed on the host: `scripts/android-toolchain.sh` downloads everything
into `/var/tmp/abfs/toolchain`, each file checked against a pinned sha256 (lib.sh `fetch`, the one
download path of the scripts).
`scripts/android-ndk.sh` does the same for the NDK and writes `/var/tmp/abfs/env.sh`, the
environment `scripts/android-env.sh` sources (and fails without, naming the script); the NDK's
host tools and sysroot are `NDK_BIN` and `NDK_SYSROOT` there, the one place their path is spelled. The pinned
NDK, JDK and shellcheck are Linux x86_64 builds: the scripts that fetch them stop on any other
host (lib.sh `need_linux_x86_64`) rather than pick another build by `uname -m`.

## Pins

| What | Version | Where it is pinned |
|---|---|---|
| JDK (Temurin) | 21.0.13.1+2 | `scripts/android-toolchain.sh` (sha256) |
| Gradle | 9.9.4 | `scripts/android-toolchain.sh` (sha256, the same as Gradle's published one) |
| Android Gradle plugin (AGP) | 9.5.3 | `tools/android-smoke/build.gradle.kts`, `tools/app/build.gradle.kts` |
| Kotlin Gradle plugin (build classpath only; no Kotlin is compiled, none is in the APK) | 2.5.0 | a `classpath` constraint in the same two files |
| SDK platform, the apps' compileSdk and targetSdk | android-36, revision 2 | `ANDROID_COMPILE_SDK` in `scripts/android-toolchain.sh` (sha256) |
| SDK build-tools | 36.0.0 | `ANDROID_BUILD_TOOLS` in `scripts/android-toolchain.sh` (sha256) |
| minSdk, the compiler's API level | 29 | `ANDROID_MIN_SDK` in `scripts/android-ndk.sh`, which writes it into `/var/tmp/abfs/env.sh` |
| ABI | arm64-v8a only | `abiFilters` in `tools/android-smoke/app/build.gradle.kts` and `tools/app/build.gradle.kts` |
| NDK | r27c (27.2.12479018), compiler for API 29 | `scripts/android-ndk.sh` (sha256), which writes `/var/tmp/abfs/env.sh` |
| Rust | 1.100.0 | `rust-toolchain.toml` (policy below) |

The SDK pins are set only in those two scripts. `scripts/android-build.sh` gives them to Gradle
(`-PabfsCompileSdk`, `-PabfsBuildTools`, `-PabfsMinSdk`; `app/build.gradle.kts` fails, naming the
property, when one is missing). A move of the platform or the
build-tools changes the version and the zip's URL and sha256 together.

The app has no Kotlin (owner decision 2026-12-17): `gradle.properties` turns the plugin's built-in
Kotlin off (`android.builtInKotlin=false`). AGP 9.5.3 still needs the Kotlin Gradle plugin on its
own classpath (its POM asks for 2.2.10); the constraint holds it at the 2.5.0 already locked and
verified, so dropping Kotlin dropped dependencies and added none. The plugins come from Google's
Maven and Maven Central at build time; Gradle keeps them
in `/var/tmp/abfs/toolchain/gradle-home`. No Gradle wrapper is checked in: the script runs the
pinned Gradle itself. The SDK directory (`/var/tmp/abfs/toolchain/sdk`) holds the build-tools and
platform zips under the names the plugin looks for. platform-tools is not needed for a build:
`gradle.properties` suppresses the plugin's missing-package warning (`MISSING_SDK_PACKAGE`), but
the build still prints `Warning: License for package Android SDK Platform-Tools not accepted.`
(the SDK has no `licenses` directory) and passes (build logs at d04a178 and 0182aec).

Every Gradle dependency, the plugins' included, is locked (`buildscript-gradle.lockfile`,
`app/gradle.lockfile`) and every downloaded file is checked against the sha256 in
`gradle/verification-metadata.xml`, all under `tools/android-smoke/` and committed; the same three
files under `tools/app/` (its lockfile is `tools/app/gradle.lockfile`: one project) for the app.
The app's were written with `--write-locks` in session g5-s8-provider: its lockfiles equal the smoke
project's, and its verification metadata is the smoke project's plus the Gradle metadata files
(`.module`, `.pom`) of kotlin-gradle-plugin-api and kotlin-gradle-plugins-bom 2.2.10, which the
constraint above resolves past. A file that
does not match fails the build. After a change of the plugin or a dependency,
`scripts/android-build.sh --write-locks` rewrites the three files (it reruns every task, so a
dependency an up-to-date task would skip is still recorded); review their diff before committing.
Run it with an empty `GRADLE_USER_HOME` for each project (Gradle's cache is otherwise
`/var/tmp/abfs/toolchain/gradle-home`, set by `scripts/android-toolchain.sh`): on a warm cache
Gradle leaves out metadata files it already has, and a cold build such as the hosted one then fails
([pitfalls](pitfalls.md)).
A failed check writes Gradle's report below `tools/android-smoke/build/` (ignored by git): the
report's place is fixed before the build script moves the build directory.

## The Rust pin

`rust-toolchain.toml` pins Rust 1.100.0 for the engine, the smoke tools and the Android target
(owner decision 2026-12-16, "Rust pin"). It stays while nothing conflicts. It moves only when
upstream requires a newer Rust (at a new `UPSTREAM` pin) or the upstream canary shows a break that
a newer Rust fixes, and the commit that moves it records which of the two, with the evidence (the
error, or upstream's requirement). A newer Rust being out is no reason. A toolchain file upstream
adds inside `bcachefs-tools/` would win there ([gaps](gaps.md) G4); the gate logs show the
`rustc -V` used.

## Moving the upstream pin

`scripts/upstream-canary.sh` tries the move on a scratch copy (below `$ABFS/canary`): it applies
`patches/` to upstream's HEAD with `git am -3`, names the first patch that does not apply, and runs
tools-sync, android-check and host-smoke there. To move the pin in this checkout, with a clean tree:

1. Set `sha`, `short` and `date` in `UPSTREAM` to the new commit.
2. In `bcachefs-tools/`: fetch that commit, `git checkout -B android SHA`, then
   `git am -3 ../patches/*.patch`; resolve a conflict inside the patch's own subject, never by
   widening it (AGENTS.md section 1.4). The lock patch (0010: ctutils, rustix, serde_json past
   their advisories, G34; log, smallvec as egui 0.38.1 asks for) is redone on the new `Cargo.lock` with `cargo update -p NAME --precise`,
   or dropped once upstream's lock is at or past those versions. For another egui, first change `tools/ui/Cargo.toml`: what
   `scripts/tools-sync.sh` then names goes into 0010, and `scripts/egui-helper-check.sh` runs. Patches 0011 to 0020 are
   winbcachefs' 0004 to 0013, the same change in each ([gaps](gaps.md) G37): drop one once upstream
   has the same change, and keep the names in `scripts/engine-tests.sh` in step; 0014 and 0017 to 0020 belong together, in order.
   0021 is our own.
3. `scripts/export-patches.sh`, and read `git diff patches/`.
4. `tools/`: let cargo update `Cargo.lock` as little as it needs (`cargo metadata`), copy a changed
   `[patch.crates-io]` entry from upstream, until `scripts/tools-sync.sh` passes.
5. Rust moves only by the policy above.
6. `scripts/ci.sh`; then correct the contracts' "at <old pin>" facts (factual correction), works.md
   and README, and commit `UPSTREAM`, `patches/` and `tools/Cargo.lock` together.

## Layout

| Path | What |
|---|---|
| `tools/fs-read` | Rust library: open a filesystem read-only through the engine (the one constructor), random access on it (`Volume`: label, UUID, stat, directory entries, bytes at an offset, symlink targets) |
| `tools/smoke-walk` | Rust library: walk a tree through `tools/fs-read`; shared by the host and Android smoke tests |
| `tools/host-smoke` | the host smoke test's binary |
| `tools/android-smoke/rust` | the app's native library (`libabfs_android_smoke.so`): the smoke test's JNI call and its USB mode's two |
| `tools/android-smoke/app` | the smoke app: one Java activity (minimal glue, no Kotlin), package `org.androidbcachefs.smoke` |
| `tools/app/rust` | the app's native library (`libabfs_app.so`): open volumes, the provider's rows and reads, the screens on Android's surface, the JNI calls (jni-boundary.md *The calls*) |
| `tools/ui` | the app's screens in Rust with egui, from plain data: does not depend on the engine, so it builds and tests alone (`cargo test -p abfs-ui`) |
| `tools/unicode-general-category` | our stand-in for an Apache-2.0-only crate that egui needs ([licences](licences.md)) |
| `tools/app` | the app (one Gradle project), package `org.androidbcachefs`: `MainActivity`, `UiView`, `UsbVolumes`, `Provider`, `ProxyRead` in `src/main`, and `DebugImageActivity` in `src/debug` (debug APK only) |
| `tools/Cargo.toml` | one cargo workspace for the crates of `tools/`, with the engine's `[patch.crates-io]` |

Build output goes to `/var/tmp/abfs/build/android-smoke` and `/var/tmp/abfs/build/app` (Gradle's
`-PabfsOut`), never into the repository. Gradle and the plugin are kept out of the home directory by `GRADLE_USER_HOME` and
`ANDROID_USER_HOME`.

## The app on the tablet

`scripts/android-build.sh` builds it without a device (also a gate); it also checks the usbfs
transport's ioctl numbers and structures (`tools/block-source/src/usb/usbfs.rs`) against the NDK's
`linux/usbdevice_fs.h`, a host test compiled with the NDK's compiler. `scripts/android-smoke.sh`
calls that, then installs and runs it. The app is a debug build, package
**`org.androidbcachefs.smoke`**, with no launcher entry. The script uninstalls it at the end of
every run, also a failed one, and with it everything the run put on the tablet: the app writes only
below its own data directory (`files/smoke.img`, `files/result.*`). `--keep` leaves it installed to
be looked at; start it by hand with `adb shell am start -n org.androidbcachefs.smoke/.SmokeActivity`
and remove it with **`adb uninstall org.androidbcachefs.smoke`**. `scripts/usb-smoke.sh` runs its
USB mode on the owner's stick, only with the owner present (see below).

## The app (goal 5)

`scripts/android-build.sh` builds `libabfs_app.so` twice: with the cargo feature `debug-image` for
the debug APK (`/var/tmp/abfs/build/app/gradle/outputs/apk/debug/abfs-app-debug.apk`) and without
it for the release APK (`.../release/abfs-app-release-unsigned.apk`: unsigned and not shrunk, built
and checked, not distributed). It checks each library's JNI exports and needed libraries (the app's one more than
the smoke app's: `libEGL.so`, through which it finds OpenGL ES), that the release library does
not export the debug-only call, that the lines a debug build logs about its screens (below) are in the debug library
only, that each APK carries its own library, that both manifests guard
the provider with `MANAGE_DOCUMENTS`, and that `DebugImageActivity` (manifest and code),
`ProviderCheck` (code) and `debuggable` are in the debug APK only. It then runs Android lint (`lintDebug`, `lintRelease`) with
Gradle `--offline`: every warning fails (`warningsAsErrors`), the report is
`/var/tmp/abfs/build/app/lint.txt`; one check is off, `ChromeOsAbiSupport` (arm64 only, as above).

The app writes only below its own data directory and never to a device. The Java glue: the
launcher activity shows `UiView`, the surface of the screens Rust draws, or the status text Rust writes
if they cannot be drawn; `UsbVolumes` asks permission for
attached mass-storage devices (class 8; Rust refuses other subclasses and protocols), opens them,
hands Rust the connection's fd, and on `USB_DEVICE_DETACHED` closes the root, then the connection,
every native call of its own on one worker thread; `Provider` is the DocumentsProvider, each method
one native call, documents opened as proxy descriptors (decision E5) read by `ProxyRead` on one
handler thread; `DiskService` shows the two notifications Rust words, the one of the open disks as a foreground
service of the type `connectedDevice` (decision of 2026-12-22, Q6, in place of E10; [plan-damage](agents/plan-damage.md) section 11).

**The report** (plan-goal6 S3), for tests over adb: the debug APK writes the full one to `files/report.txt` each time `DebugImageActivity`
is started with an image. The name `.` is refused, so nothing is opened and the disks stay as they are. Remove an old file first and
wait for the new one, as the activity does not wait. Not yet run on the tablet:

```sh
adb shell run-as org.androidbcachefs rm -f files/report.txt
adb shell am start -W --activity-multiple-task -n org.androidbcachefs/.DebugImageActivity --es image .
adb exec-out run-as org.androidbcachefs cat files/report.txt
```

**The screens over adb** (plan-goal6 S7, `tools/app/rust/src/view/watch.rs`, debug APK only): whenever what is on the screen changes, logcat
gets one line under the tag `abfs`: the surface's size and the part of it that the bars leave, the density, the size of text, dark or not,
the option for unverified files, each open root by its id with its state, then every button and box with its name and its edges in pixels.
A second line counts the frames and their times. Neither gets into the report. An example, shortened:

```
ui-smoke: screen size=1200x1920 area=0,40,1200,1860 ... disks=8a3c...:open:NoDamageRecorded | Settings @1100,50,1180,122 | ...
ui-smoke: frames=12 new=3 ms=9.4 longest=4.0 at=1.234
```

`scripts/ui-smoke.sh` taps by these lines, on the smoke image, without a stick (only when the brief says so). It installs the debug APK
that is there, builds nothing, and its head says what it checks and which of the tablet's settings it changes and puts back. Its log is
`/var/tmp/abfs/logs/ui-smoke.log`, its pictures are in `ui-smoke-pictures` beside it, for whoever checks the run to look at. **It has not run
on the tablet yet.**

**The debug image root** (decision E11; jni-boundary.md *Debug-only*): in the debug APK only,
`DebugImageActivity` opens an image file in the app's files directory as a root. Exported, but only
holders of `android.permission.DUMP` may start it: adb's shell has it (measured on the tablet,
[probes/provider.md](probes/provider.md)). `scripts/usb-provider-smoke.sh --phase image` does what
follows (only when the brief says so):

```sh
adb install -r /var/tmp/abfs/build/app/gradle/outputs/apk/debug/abfs-app-debug.apk
adb shell -T "run-as org.androidbcachefs sh -c 'mkdir -p files && cat > files/smoke.img'" \
  < /var/tmp/abfs/images/smoke/smoke.img     # as scripts/android-smoke.sh pushes it
adb shell am start -n org.androidbcachefs/.DebugImageActivity --es image smoke.img
adb shell am start -W --activity-multiple-task -n org.androidbcachefs/.DebugImageActivity \
  --es check 8a3c1e52-6b0d-4c3f-9f1e-0123456789ab   # the self-check of that root
adb exec-out run-as org.androidbcachefs cat files/selfcheck.result
adb uninstall org.androidbcachefs
```

adb's shell may not query the provider itself (no `MANAGE_DOCUMENTS`, Android 16, measured
2026-12-20, [probes/provider.md](probes/provider.md)). So the debug-only `ProviderCheck` (owner
decision 2026-12-20, option A) checks it from inside the app's own uid: the root's flags, every
document walked and read through its proxy descriptor and hashed, each write mode tried, every
document through the root's tree URI and one outside a subdirectory's tree. It writes
`files/selfcheck.manifest` and `files/selfcheck.result`, and logs `selfcheck ROOT: done: ok, N
entries` (or `failed: ...`) under the tag `abfs`; the script compares both with what it expects.

**The replug check** (`scripts/usb-provider-smoke.sh --phase replug`, the owner present with the
stick): with the extra `--es held large-128m.bin` beside `check`, `ProviderCheck` opens that file,
reads its start and logs `step: holding`; waits for the root to go, reads the old descriptor at a
quarter of the file (it must fail with `EIO`) and logs `step: unplugged`; waits for the root to come
back, reads the old descriptor at half the file (`EIO` again), logs `step: replugged`, and reads the
file whole through a new open of the same document id. Each wait ends after 300 s with a failure.
The script prompts the owner at each step, never stops the app in between, and fails if its pid
changes or a descriptor's release is seen to log an error. An `EIO` alone proves nothing: for each
of the two reads the app must have logged `Gone: handle N: its volume was closed`, with the same N.
A failed open after the replug is shown at once, and the wait goes on.

On the replug the permission given before is gone (Android drops it with the device). Because of the
attach filter Android itself asks whether to open the app for the device, also with another app in
front, unless the tablet's set-up is not finished or an app that may manage USB is in front and
holds such questions back; "OK"
gives the permission and starts `MainActivity` in the running process (`onNewIntent` if it is there),
which opens the stick with no second question. Dismissed, nothing opens until the app is started by
its icon, which asks for the permission. "Always open" makes later plug-ins open with no question.
(Read in AOSP's `UsbProfileGroupSettingsManager` and `UsbConfirmActivity`, main, 2026-12-22; not
looked at on the tablet.) So the stick may be open before the script's prompt is answered: the walk
and replug phases look for the open in the log from before the prompt.

## Local set-up: where things go, and adb

- Everything the scripts write outside the repository goes below one root, `ABFS` (default
  `/var/tmp/abfs`; set in `scripts/lib.sh`): downloads, toolchains, the sysroot, build output,
  images and logs. A script's log can be moved with `LOG=...`.
- The scripts use `$ADB` if set, else the `adb` on `PATH`; they set no adb server. adb talks to the
  server that `ADB_SERVER_SOCKET` names (default `tcp:localhost:5037`).
- From a container: the tablet is plugged into the host, so the adb server runs there and must
  listen beyond the host's loopback, for example `adb -a nodaemon server start` on the host. In
  the container, set `ADB_SERVER_SOCKET=tcp:HOST:5037`, where HOST is the name the container
  runtime gives the host (for example `host.containers.internal` under Podman,
  `host.docker.internal` under Docker). Use the same adb version on both sides. The server then
  accepts connections from the network: keep it to a trusted machine.
- Over Wi-Fi the container's own adb talks to the tablet directly: leave `ADB_SERVER_SOCKET` unset
  (`env -u ADB_SERVER_SOCKET adb connect IP:PORT`), then pass `--serial IP:PORT` to the scripts. An
  install over Wi-Fi has both failed (below) and worked (2026-12-20, session g5-s9-e2e, the app's
  debug APK).

## The JNI boundary of the smoke test

One call, `SmokeActivity.runSmoke(filesDir: String): String`, hand-written JNI over `jni-sys`, not
uniffi: one function that passes a string and returns one needs no generated bindings, and uniffi
would bring its bindgen step, JNA in the APK and licences the owner has not looked at yet
([gaps](gaps.md) G15). The Java activity only loads the library, makes the call on a worker thread
and shows the returned text; it has no real UI, so egui (the owner's choice for the real UI) is not
used here. Rust does the rest: it opens `smoke.img` in the files directory read-only, hands the
engine the descriptor (`FileSource::from_fd`, which opens `/proc/self/fd/N` again, read-only,
[gaps](gaps.md) G10), writes `result.manifest` or `result.error` whole (a `.tmp` file, then a
rename) and logs each line to logcat under `abfs-smoke`, then `done: NAME, N bytes`. An error, or a
caught panic, becomes the text of `result.error` (`opening smoke.img: ...`, `engine: ...`); nothing
is thrown. After the first panic every call fails with a message naming the poisoned engine
([jni-boundary](contracts/jni-boundary.md)). A library that does not load is not caught: the app
crashes, and `scripts/android-smoke.sh` reports the crash.

**The USB mode** (plan-goal5 S5, decision E8): started with the extra `mode=usb` (and `walks`, an
int, default 1), the activity finds the attached interfaces of class 8, subclass 6, protocol 0x50,
asks the user's permission for the one device that has one, opens it and calls
`runUsbSmoke(filesDir, fd, deviceName, walks)` on a worker thread, closing the connection when it
returns. Rust duplicates the fd (`Usbfs`), opens `Aligned<UsbDisk<Usbfs>>` on the calling thread,
and walks it on the engine thread `walks` times, logging each walk's entries, file bytes and time;
every walk must read the same tree; the first failure ends it as `engine: walk K of N, failed
after T s: ...`. No descriptor is checked in `/proc/self/fdinfo` (the usbfs fd is open for
writing, as usbfs needs); the guard is the command allow-list, and the engine's write counter must
stay 0. With no such device, two, a refused permission or a failed `openDevice`, Java calls
`usbNotOpened(filesDir, devices, granted)` and Rust writes why. The results are those of the image
mode. `scripts/usb-smoke.sh` (`--phase walk`, `--phase unplug`, both by default; `--serial`,
`--walks`, `--keep`, `--no-install`) compares the walk with `usb-stick.manifest` ([usb-stick](usb-stick.md)), and
in the unplug phase starts 1000 walks and tells the owner to pull the stick once it is open: a
walk's error is expected, with the app alive and no crash. Its adb is `$ADB`, the one on `PATH`, or
`$HOME/.local/android/platform-tools/adb`; the device `--serial`, `$ANDROID_SERIAL`, or the one
`adb devices` lists (a Wi-Fi device's `IP:PORT`). An install of the APK over Wi-Fi adb hangs or
drops on the owner's tablet: install it once over USB (`adb install -r` the APK
`scripts/android-build.sh` made), then run `scripts/usb-smoke.sh --no-install` over Wi-Fi (port
5555). `--no-install` neither builds nor installs, fails if the app is not installed, prints when
it was last updated, and at the end keeps the app and removes only its results.
