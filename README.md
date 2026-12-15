# androidbcachefs

Read a bcachefs disk on Android, from a normal app, over USB OTG. Read-only.

## Where it stands

- The engine, bcachefs-tools userspace (Rust) at upstream 11c35f7 plus five small patches in
  `patches/`, **compiles for Android** (`aarch64-linux-android`, API 29).
- On a Linux host it **reads a bcachefs image file read-only** and returns the right listing and
  file contents (`scripts/host-smoke.sh`).
- **Nothing has run on a phone yet.** A smoke-test app that reads an image file through the engine
  builds (`scripts/android-smoke.sh`, [build](docs/android-build.md)); it has not run on the tablet.
  There is no USB support and no DocumentsProvider.
- A probe on one tablet showed that an app is killed by Android's seccomp filter when it uses
  io_uring or the kernel keyring; the engine has to avoid both ([probe](docs/probes/seccomp.md)).
  Patches 0004 and 0005 do that; unproved until the app runs.

What is proved and how: [docs/works.md](docs/works.md). What is missing: [docs/gaps.md](docs/gaps.md).
The goals: [ROADMAP.md](ROADMAP.md).

## What it will not do

Write to a disk. It also does not use root, Shizuku, FUSE or kernel modules, and reads only bcachefs.

## Building

Not usable by others yet: the Android toolchain is set up by hand
([gaps](docs/gaps.md) G3). With `/var/tmp/abfs/env.sh` in place:

```
scripts/android-check.sh    # rebuild bcachefs-tools/ from UPSTREAM and patches/, check for Android
scripts/host-smoke.sh       # make a test image, read it through the engine on the host
```

Contributors: [AGENTS.md](AGENTS.md).

## Licence

GPL-2.0, as the engine ([LICENSE](LICENSE)). `third_party/linux-keyutils` is Apache-2.0 OR MIT.
