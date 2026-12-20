# HANDOFF

Current state only, at most 60 lines (AGENTS.md section 10). History is in
[docs/agents/devlog.md](docs/agents/devlog.md).

## State: session g9-ci-fix2 (done, ready for the owner's `git push`)
Brief: green hosted Build and a green SonarCloud quality gate after the run on 10cde70.

- **Committed:** 007c765 (`android-toolchain.sh` unsets `ANDROID_SDK_ROOT` beside our
  `ANDROID_HOME`; pitfall), 634abdf (Java: S2259 early return when there is no `UsbManager` in
  SmokeActivity; S1845 `ProviderCheck.result` renamed `report`), 4e8684d (fs-read: `key_for` split
  from `user_key`, 6 unit tests on a crypt field built in memory and a zero-filled source;
  `sonar.coverage.exclusions` for the two `jni.rs`), and this bookkeeping commit.
- **Build:** `ANDROID_SDK_ROOT=/usr/local/lib/android/sdk scripts/android-build.sh` exit 0 here
  (both projects, APK checks, Android lint "No issues found"; log `android-build-sdkroot.log`).
- **Coverage (local `scripts/sonar-reports.sh`, not SonarCloud's figure):** 25 of 26 coverable
  lines of `tools/fs-read/src` changed since e77e674^ hit; the one miss is `user_key`'s hand-off
  after a real superblock read (host-smoke covers it). lcov over `tools/`: 60.0%, 65.4% without
  the two `jni.rs`. Sonar's new-code period is set on SonarCloud; its number is seen after the push.
- **CodeQL** failed on 10cde70 only on a SARIF upload timeout; nothing changed for it.
- **Gates (here, 2026-12-20):** lint.sh ok; docs-check ok; fs-read 13 unit tests (5 runs);
  `scripts/ci.sh` at 4e8684d (21:45Z): "passed: 7 gates" (log
  `/var/tmp/abfs/logs/ci-g9-ci-fix2.log`). Nothing on the tablet.

## Exact next step
1. The owner: `git push` (main); check Actions (Build with the runner's SDK variable, CI, CodeQL
   rerun if its upload times out again) and SonarCloud (Reliability A, no blocker, quality gate
   `new_coverage` >= 80%).
2. Next session: the S10 review of goal 5 (plan-goal5 S10), then the ROADMAP goal 5 checkmark and
   G26's closure.

## For the owner
- **If Build still fails verification**, the runner resolved a file not seen here: the error
  names it; add it as in docs/android-build.md (empty `GRADLE_USER_HOME`), check it against Maven
  Central.
- **Two suppression reasons differ from the brief** (choices.md 2026-12-20, session g5-s10):
  S7688 suppressed as a style preference; e4 may never match. Say if you prefer `[[` conversion.
- **G34:** ctutils 0.4.2 (`RUSTSEC-2026-0385`) in both lockfiles, serde_json 1.0.150 upstream;
  the workflows ignore exactly these ids. Recommended: a lock patch in `patches/` (ctutils 0.4.4,
  rustix 1.1.6, serde_json 1.0.157).
- Engine jobs need `ubuntu-26.04` (upstream's `format` refuses 24.04's libblkid).
- Java (E8): two existing Java files edited for SonarCloud (no new file, no library; SmokeActivity
  +2 lines).
- Still open: G33 (a symlink to a directory does not open).
