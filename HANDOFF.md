# HANDOFF

Current state only, at most 60 lines (AGENTS.md section 10). History is in
[docs/agents/devlog.md](docs/agents/devlog.md).

## For the owner
- **"Before goal 5" is checked off.** CI is local for now: `scripts/ci.sh`, "passed: 7 gates" at
  d76d41d. GitHub CI waits until you push (your decision of 2026-12-16). The upstream canary
  exited 0, but upstream's HEAD is still the pin (66f0d49, 0 commits after it). So the run proves
  that the canary works from start to finish. It does not yet prove the series on a newer
  upstream. G9 stays open for hosted CI and a scheduled canary.
- **Goal 4 is complete.** Review-goal4 open: 0 must, 0 should, 1 nit (finding 45, deferred to
  the upstream offer, session K).
- **Finding 18 (G22) done, not run on the tablet:** the library sends its process's stderr to
  logcat (tag `abfs-smoke`, prefix `stderr: `, priority warn). A tablet run shows it working
  only when you ask for one.
- **`Aligned` in the upstream series:** about 240 lines of 0006 with no caller in the engine
  (D3). Keep it, or move it to `tools/block-source` before the series is offered upstream.
- Still open from before: minSdk set in `android-ndk.sh` (finding 25, choices.md); the new
  engine dependencies with the pin (licences.md); AGP's Kotlin Gradle plugin held at 2.5.0; the
  app crashes if the library does not load; Gradle scripts in Kotlin DSL; "flushes are counted"
  partly met; the B11 contract change; upstream bug (`format` with a passphrase skips
  `--source`); G15 before any publication; G2.

## State: session pre-goal5-gates
- **Ran (dev container, 2026-12-19):** `scripts/upstream-canary.sh` at e30c4b3, 17:05:55Z to
  17:27:03Z, exit 0 (log `/var/tmp/abfs/logs/upstream-canary-pre-goal5.log`): all 9 patches
  apply, the re-export differs in 0 files, `tools/Cargo.lock` is unchanged, and tools-sync,
  android-check and host-smoke pass. Afterwards `/var/tmp/abfs/canary` (3.5 GB) was removed;
  `/var/tmp` has 49 GB free. `scripts/docs-check.sh` ok.
- **Committed:** this session's docs commit only (works.md canary row and CI section, ROADMAP
  "Before goal 5" checked, G9 status, devlog, this file). No script or code changed, so ci.sh was
  not rerun. bcachefs-tools/, patches/, docs/contracts/ and UPSTREAM untouched.
- **Uncommitted:** nothing (`git status` clean apart from `tools/target/`).

## Exact next step
1. Goal 5 plan session (plan only, as a brief with gap ids, like plan-g10): a USB mass storage
   `BlockSource` in Rust (SCSI over USB bulk, behind the Android USB host API; G10's remaining
   USB part), minimal Java for the USB permission (a Java-growth item for the owner, AGENTS
   section 2), then the [DocumentsProvider](docs/contracts/documents-provider.md) (G21); egui
   later.
2. Rerun `scripts/upstream-canary.sh` when upstream moves past 66f0d49. Then remove
   `/var/tmp/abfs/canary`.
3. Tablet runs (d927972, 0c4b277, seccomp-probe changes, the stderr pump) only when the owner
   asks.
