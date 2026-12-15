# Brief: project structure, contracts and rules (docs only, no code)

Work in ~/androidbcachefs on branch main. Do not push. Never sudo. Never rewrite history. Do NOT edit scripts/run-gated.sh. Never touch block devices. Do not change Rust or Kotlin code in this session: docs only.

**This session runs under a usage watchdog and may be stopped at any moment.** Commit after every finished item, small and path-limited (`git commit -- <paths>`, never `-a` or `add -A`). Keep the top of HANDOFF.md current (Done, State, exact next step). If blocked by a decision only the owner can make, stop, write HANDOFF.md and say NEED_MANAGER.

Identity: author and committer "Thomas Barth <windwerfer@gmail.com>". Every commit message ends with a blank line and exactly:
```
Assisted-by: Claude Opus 5.5 via Claude Code (implementation)
Assisted-by: Grok (project management and review)
```

## Reference
/workspaces/winbcachefs is a sister project (read-only for you; never modify it). Read its AGENTS.md, docs/contracts/README.md, docs/contracts/code-quality.md, docs/agents/claude-loop.md and the head of docs/agents/decisions.md, and copy the skeleton, adapted to Android. Its lessons: its HANDOFF grew to 1158 lines; contracts were added late and needed four cleanup sessions; session artefacts were not gitignored at first.

## Project facts (do not invent beyond these)
- Goal: read bcachefs on Android from a normal app. Product promise: read-only. Write support is "later, not planned"; no doc promises it, gives it a phase or a date.
- Engine: bcachefs-tools userspace (Rust), upstream pinned in UPSTREAM; changes to upstream only as a minimal series in patches/.
- Languages: Rust for the core, block backends and mass-storage (SCSI over USB bulk); Kotlin only for the thin Android layer (USB permission, DocumentsProvider, UI), joined over JNI (uniffi preferred).
- Scope: a normal app reading a USB OTG disk via the Android USB host API. Root, Shizuku, FUSE, kernel modules and other filesystems are not goals: no doc gives them a stage, phase or promise.
- Toolchain: NDK r27c, API 29, aarch64-linux-android; env in /var/tmp/abfs/env.sh.

## Items
1. `AGENTS.md`: same section skeleton as winbcachefs (what it is; orientation order; never break these; working rules; gates; git; NEED_MANAGER; definition of done; upstream contact; picking work; code style; progress documents). `CLAUDE.md` is one line: `@AGENTS.md`. Merge whatever session 1 already wrote there.
2. `docs/contracts/` with README.md index and short normative files (each at most ~150 lines): `code-quality.md` (adapted from winbcachefs, plus Kotlin rules), `block-source.md` (the backend trait: image file and USB; read-only; error model), `jni-boundary.md` (what crosses Rust/Kotlin, threading, errors, no panics across the boundary), `documents-provider.md` (what other apps see; read-only behaviour), `test-images.md` (images are built in files, never on real devices without the owner). Rule in README: a contract changes only by an owner decision recorded in decisions.md.
3. Progress documents with hard size rules written into AGENTS.md:
   - `HANDOFF.md`: current state only, at most 60 lines; history goes to the devlog.
   - `docs/agents/devlog.md`: append-only, one short entry per session.
   - `docs/agents/decisions.md`: dated owner decisions with reasons. Seed with the facts above (languages, read-only promise, normal-app scope only (no root or long-shot goals), Claude-only implementation, repo lives in ~/androidbcachefs for now).
   - `docs/pitfalls.md`: things that broke, with cause and fix (seed: bionic `__errno_location` vs `__errno` in linux-keyutils; `SocketAddrExt` missing on Android in plymouth.rs; `/workspaces` is root-owned).
   - `docs/works.md`: proven facts, each with the command that proves it. Only add what is actually proved.
   - `docs/gaps.md`: numbered gaps G1… with status.
   - `ROADMAP.md`: goals as checkable gates, in order: (1) engine compiles for Android; (2) host smoke test: list a directory of a bcachefs image file through the block-source trait; (3) Android smoke test: same on Thomas's tablet over adb, from a file (no emulator: his computer is too slow); (4) code-quality review stage (only after smoke tests 2 and 3 pass): a dedicated review session against docs/contracts/code-quality.md, findings recorded and fixed in small briefs; (5) USB OTG read-only MVP with DocumentsProvider . Only these real goals; nothing with root or long shots. No hour estimates. Plus a "Measured sessions" table (date, session, minutes, quota used, result), real numbers only; leave it with the header and the rows the manager gives you: none yet unless HANDOFF/devlog of session 1 has them.
4. `.gitignore`: make sure prompts/*.json, *.err, *.stream.jsonl, *.stream.offset, *.usage, *.stop-reason, *.session-id, *.wrapup.* are ignored.
5. `docs/agents/claude-loop.md`: how sessions run here (brief committed first, run-gated.sh, quota gates set by the owner, the manager verifies every gate independently, flakes recorded with numbers, never silently rerun).

## Gates
- Every file above exists and respects its size rule (`wc -l`).
- No doc promises write support or gives a time estimate (`grep -riE 'write support|hours|weeks'` and check each hit).
- Host `cargo check -p bcachefs-kernel` and scripts/android-check.sh behave exactly as before (docs-only session).
- `git status` clean except files that are not yours.

## Additions from the winbcachefs review (do these too)
6. Devlog: `git mv log/devlog.md docs/agents/devlog.md` (do not create a second one). Note in it that e779394 and 4dfe11c carry only one Assisted-by line (do not rewrite them).
7. Shrink HANDOFF.md to the current state (at most 60 lines); move decisions, gate tables and commit lists to devlog/decisions/works.
8. Short honest `README.md`: read-only, compiles for Android, nothing runs on a phone yet. Route session 1's open findings (io_uring, keyctl, /sys, /proc, /dev, O_DIRECT, BLK ioctls) into `docs/gaps.md` as unverified items.
9. `docs/gaps.md` G1: Android's seccomp may kill the process on io_uring or keyctl instead of returning an error, so the fallback never runs. Probe: a minimal arm64 binary on Thomas's tablet over adb (no emulator), before smoke test 3. Also a gap for the upstream linux-keyutils `__errno` fix ("drop third_party once a release has it"); do not file the PR yourself, write it as a NEED_MANAGER item.
10. `third_party/linux-keyutils/PROVENANCE`: source, crates.io sha256 of 0.2.5, changed files; plus a script check that `diff -r` against a fresh download differs only in `src/errors.rs`.
11. `scripts/run-gated.sh`: record in docs/agents/claude-loop.md that it is a copy of winbcachefs's (give the source commit) and that it must not diverge silently. Do not edit the script.
12. `scripts/docs-check.sh` as a gate: required files exist, line limits (HANDOFF ≤60, each contract ≤150), banned promise phrases with an explicit allow-list, and every new commit since this session has both Assisted-by trailers. Replace the grep gate below with this script.
13. AGENTS.md must say: the bcachefs-tools clone is not usable standalone (patches depend on ../third_party); android-check takes about 5 minutes cold, so run it in the background with a log (also in pitfalls.md); there are no Kotlin gates yet (pins for AGP/Gradle/Kotlin/uniffi and minSdk 29 come when the Android layer starts).
14. decisions.md: the engine is GPL-2.0, so the APK is too; store distribution is out of scope until the owner decides. Quota rule (owner decision 15 Dec 2026): androidbcachefs runs on its own Claude account (wasserkraftwerk, the default login) and uses up to 70% of the five-hour window and 20% of the weekly quota: sessions start below five_hour 0.60, stop at 0.65, wrap up by 0.70, weekly cap 0.20. winbcachefs stays on the old account, so the two no longer share a limit.
15. ROADMAP: before goal 2, "CI and an upstream canary (warns, does not fail)". The sessions table gets its first row from the manager's numbers below.
16. gaps.md items (do not fix in this session): the NDK r27c/API 29 setup lives only in /var/tmp/abfs/env.sh (needs scripts/android-ndk.sh with sha256); rust-toolchain.toml at the root may lose to upstream's inside bcachefs-tools/ (verify, then android-check.sh should print rustc -V and NDK version); android-deps.sh rebuilds only on version change, not on recipe change (needs a recipe stamp).
17. .gitignore: only add `prompts/*.wrapup.*`; verify with `git status --ignored`.

## Manager's numbers and facts (use these; do not invent others)
### G1 is answered (item 9 changes: do not write G1 as open)
The probe ran on 14 Dec 2026; `docs/probes/seccomp.md` exists (read it, link to it, do not rewrite it). Result on the Lenovo TB336FU (Android 16, API 36, kernel 5.15 GKI): inside an app, SIGSYS kills the process on io_uring_setup, io_uring_enter, io_uring_register, keyctl, add_key and request_key. Everything else tested works: membarrier, futex, preadv2, pwritev2, fallocate, O_DIRECT, sched_setaffinity, clone3. The adb shell user has no filter. Limits: one device, one Android version (API 29-35 untested).
Planned fix, to be built in the Android smoke test (stage 3 of the roadmap), NOT in this session: on Android, blkdev.rs picks synchronous IO without trying IoUring::new; keyring.rs request_key returns ENOKEY without calling keyctl (revoke_key in checksum.rs also touches the keyring); the app passes keys directly. A SIGSYS handler was rejected because it would affect the whole process. The two patches are proven inside the Android smoke test (an app on the tablet reading an image file), not in a separate test.
Put this into docs/gaps.md (G1 status: answered, fix planned), docs/works.md (what works, with the command from docs/probes/seccomp.md), docs/pitfalls.md (the SIGSYS kill), ROADMAP.md (stage 3 includes the two patches) and decisions.md (SIGSYS handler rejected). No code now.

### Device tests
They run on Thomas's Lenovo tablet over adb, no emulator (his computer is too slow). He plugs it in; the adb server runs on his host (`export ADB_SERVER_SOCKET=tcp:host.containers.internal:5037`).

### Measured sessions rows (item 3 and 15; real numbers, UTC, 14 Dec 2026; both on the old account)
| date | session | minutes | quota used | result |
| 2026-12-14 | session 1 (engine compiles for Android), about 17:51-18:23 | about 32 | five_hour 0.31 -> 0.48, weekly 0.32 -> 0.33 | stopped at the usage limit, wrapped up |
| 2026-12-14 | seccomp-probe-1, 22:31-22:34 | about 3 | five_hour 0 -> 0.05, weekly 0.35 | exit 0, G1 answered |
