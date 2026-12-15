# HANDOFF

Current state only, at most 60 lines (AGENTS.md section 10). History is in
[docs/agents/devlog.md](docs/agents/devlog.md).

## Needed from the owner: the tablet back on adb
The Lenovo TB336FU (HA2A7MWP) was listed by `adb devices` at the start of smoke-android-1
(2026-12-15, about 22:20 local) and was gone from 22:49 on; it did not come back within 30 minutes.
The Android smoke test needs it. Please:
1. plug the tablet into your computer again (a data cable, not a charge-only port);
2. unlock it, and accept the "Allow USB debugging?" prompt if it shows (tick "always allow");
3. check on your host that `adb devices` lists exactly `HA2A7MWP  device`, with the adb server
   still listening for the container (`ADB_SERVER_SOCKET=tcp:host.containers.internal:5037`).
The tablet was not changed by this session: only `getprop` and `pm list packages` ran on it;
nothing was installed, pushed or started.

## Last session: smoke-android-1 (2026-12-15), stopped at the device run
Goal 3. Done and committed:
- G1 patches: 0004 (`blkdev::init()` without `IoUring::new` on Android), 0005 (`request_key`
  returns ENOKEY without `keyctl` on Android; `revoke_key` is CLI-only). Non-Android unchanged.
- linux-keyutils 0.2.5 -> 0.2.6 in `third_party/` (same one-line errno change), PROVENANCE with the
  crate's sha256; `scripts/keyutils-check.sh` now also checks that change exactly.
- `tools/` is one cargo workspace; the walk is `tools/smoke-walk`, used by `tools/host-smoke`
  (same output) and by `tools/android-smoke/rust` (one JNI call returning the manifest).
- The app `tools/android-smoke` (package `org.androidbcachefs.smoke`, debug) and
  `scripts/android-smoke.sh`; toolchain and pins in [docs/android-build.md](docs/android-build.md).

Gates, dev container, at 561fa29:
- `scripts/android-check.sh`: exit 0 (also after each of the two patch commits).
- `scripts/host-smoke.sh`: exit 0 (also at b93e34a). `keyutils-check.sh`, `docs-check.sh`: exit 0.
- `scripts/android-smoke.sh`: builds the library and the APK, then exit 1 at the device check
  (`need exactly one authorized device on adb`). Never ran on the tablet; no negative run yet.

Choices made (no owner decision needed):
- Hand-written JNI over `jni-sys` 0.4.1 (MIT OR Apache-2.0, new dependency), not uniffi (G15).
- The image goes into the app's files directory by `adb exec-in run-as`: no scratch file on the
  tablet. The engine gets the Kotlin-opened file as `/proc/self/fd/N` (G10).
- `RUSTC_BOOTSTRAP` stays in the scripts (`scripts/lib.sh`): writing `tools/.cargo/config.toml` was
  not permitted in this environment.

## Open questions for the owner
- G17: the APK bundles kotlin-stdlib (Apache-2.0) in a GPL-2.0 app. G15: uniffi and JNA licences.
- G2: whether and when the linux-keyutils fix is offered upstream (sessions do not file it).
- code-quality.md's *Gates* section still says the pins "come with the Android layer"; they are in
  docs/android-build.md now. A contract edit needs a decisions.md entry (contracts README rule 1).

## Exact next step
With the tablet on adb: `scripts/android-smoke.sh > /var/tmp/abfs/logs/android-smoke.log 2>&1` in
the background, twice; then once with `--expect` on a copy of the manifest with one hash changed
(must exit 1). A SIGSYS or other crash is a finding: read `adb logcat -d -b crash`, fix it if it is
G1's class, else record it. Then record: works.md (model, Android version, ABI), ROADMAP goal 3
ticks, G1 closed by 0004/0005. After goal 3: the CI and upstream-canary work (G9; needs a runner,
the toolchain scripts and a cache of the downloads), or goal 4's code-quality review.
