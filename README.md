# androidbcachefs

Read a bcachefs disk on Android, from a normal app, over USB OTG. Read-only.

## Where it stands

- The engine, bcachefs-tools userspace (Rust) at upstream 11c35f7 plus seven small patches in
  `patches/`, **compiles for Android** (`aarch64-linux-android`, API 29).
- On a Linux host it **reads a bcachefs image file read-only** and returns the right listing and
  file contents (`scripts/host-smoke.sh`).
- **In an app on one Android tablet** (Android 16) it reads the same image file read-only, with
  the same result (`scripts/android-smoke.sh`, [build](docs/android-build.md)). The image is
  pushed over adb into the app's own storage: there is no USB support and no DocumentsProvider.
- A probe on that tablet showed that an app is killed by Android's seccomp filter when it uses
  io_uring or the kernel keyring ([probe](docs/probes/seccomp.md)); patches 0004 and 0005 keep the
  engine off both, and the app runs.

What is proved and how: [docs/works.md](docs/works.md). What is missing: [docs/gaps.md](docs/gaps.md).
The goals: [ROADMAP.md](ROADMAP.md).

## What it will not do

Write to a disk. It also does not use root, Shizuku, FUSE or kernel modules, and reads only bcachefs.

## Building

On Linux x86_64 only (the pinned NDK, JDK and shellcheck are built for it). Every download is
checked against a pinned sha256 and goes below `/var/tmp/abfs`:

```
scripts/android-ndk.sh      # the NDK, and /var/tmp/abfs/env.sh, which the Android builds source
scripts/ci.sh               # every gate that needs no device (it runs android-ndk.sh first)
scripts/android-check.sh    # rebuild bcachefs-tools/ from UPSTREAM and patches/, check for Android
scripts/host-smoke.sh       # make a test image, read it through the engine on the host
scripts/android-smoke.sh    # the same in an app on a tablet over adb (see AGENTS.md first)
```

Contributors: [AGENTS.md](AGENTS.md).

## Licence

GPL-2.0-only, as the engine ([LICENSE](LICENSE)). `third_party/linux-keyutils` is Apache-2.0 OR MIT.
What the library and the APK contain, with licences: [docs/licences.md](docs/licences.md).
