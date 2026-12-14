# Brief: seccomp probe on Thomas's tablet (gap G1)

Work in ~/androidbcachefs on branch main. Do not push. Never sudo. Never rewrite history. Do NOT edit scripts/run-gated.sh. Never touch block devices. Do not change bcachefs-tools/, patches/ or third_party/.

**Small budget: this session is stopped after about 10% of the five-hour window.** Commit after every finished step, small and path-limited (`git commit -- <paths>`, never `-a` or `add -A`). Keep the top of HANDOFF.md current (Done, State, exact next step). If blocked by something only the owner can decide or do, stop, write HANDOFF.md and say NEED_MANAGER.

Identity: author and committer "Thomas Barth <windwerfer@gmail.com>". Every commit message ends with a blank line and exactly:
```
Assisted-by: Claude Opus 5.5 via Claude Code (implementation)
Assisted-by: Grok (project management and review)
```

## Question
Android's seccomp filter may kill a process (SIGSYS) on syscalls the engine uses, instead of returning an error (ENOSYS/EPERM), so the engine's fallbacks never run. Find out, per syscall, which happens on the real device.

## Device and tools (facts)
- Tablet: Lenovo TB336FU, adb serial HA2A7MWP, Android 16 (API 36), arm64-v8a, kernel 5.15 GKI. It is plugged into the host.
- adb: `~/.local/android/platform-tools/adb` with `export ADB_SERVER_SOCKET=tcp:host.containers.internal:5037` (the server runs on the host; do not start or kill a server).
- NDK: `source /var/tmp/abfs/env.sh` (NDK r27c at /var/tmp/abfs/ndk/android-ndk-r27c, API 29 clang).
- No Java and no Android SDK are installed. You may download into /var/tmp/abfs/ only (no sudo): a JDK tarball, Android SDK build-tools/platform android.jar. Never install system-wide.

## Steps
1. `tools/seccomp-probe/probe.c` (plain C, no deps): for each test, fork; the child does the syscall via `syscall()` with harmless arguments and `_exit()`s with a code; the parent reports per test one of: `ok`, `errno=<NAME>`, `killed by SIG<NAME>` (SIGSYS = seccomp kill). Tests at least: io_uring_setup, io_uring_enter, io_uring_register; keyctl (KEYCTL_GET_KEYRING_ID on the session and user keyrings), add_key, request_key; membarrier (liburcu uses it: MEMBARRIER_CMD_QUERY and the private expedited register), futex, preadv2, pwritev2 on a temp file, fallocate, sched_setaffinity, clone3, open with O_DIRECT on a temp file. One output line per test, same text on stdout and logcat (tag `abfs-probe`) when built as a library.
2. `scripts/seccomp-probe.sh`: build with the NDK clang, `adb push` to /data/local/tmp, run as the shell user, print the results. Run it. This is the shell-user baseline; note that app processes get a stricter filter from zygote, so this is not the final answer.
3. App context (the real answer): a minimal APK with no Java/Kotlin code (`android.app.NativeActivity`, `hasCode="false"`), whose native lib runs the same tests in ANativeActivity_onCreate, logs them, then finishes. Build without Gradle (aapt2 link, zip, zipalign, apksigner with a debug key in /var/tmp/abfs/), `adb install`, start it with `adb shell am start`, read `adb logcat -d -s abfs-probe`, then `adb uninstall`. Put the build in `scripts/seccomp-probe-app.sh`, sources under `tools/seccomp-probe/app/`. targetSdk 36 and minSdk 29.
4. Write `docs/probes/seccomp.md`: device, date, both result tables (shell user, app), the exact commands, and one paragraph on what it means for the engine (which fallbacks must exist and which syscalls must never be called). Real outputs only; nothing invented.
5. Update HANDOFF.md briefly (it may grow to at most 70 lines; trim older detail into docs/probes/seccomp.md if needed).

If step 3's tool downloads or signing get stuck, commit what works, describe the blocker in HANDOFF.md and stop; steps 1, 2 and 4 with the shell results already have value.
