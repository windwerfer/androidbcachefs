# HANDOFF

Current state only, at most 60 lines (AGENTS.md section 10). History is in
[docs/agents/devlog.md](docs/agents/devlog.md).

## For the owner (question: contract sync)
- **`docs/contracts/block-source.md` error table:** finding 44 added a sixth error kind,
  `Geometry` (`EINVAL`, a bad size, block size or transfer limit at construction). The contract's
  table lists five kinds and says "the error says which of these it is", so it is now behind the
  code. Options: (a) add one row `Geometry | the size, block size or transfer limit is not a
  source's | EINVAL` (recommended, factual); (b) leave the contract and fold `Geometry` back into
  `OutOfRange`. The session did not edit the contract (brief).
- **Engine errors on Android (finding 18):** the clean fix pumps stderr to logcat inside the
  library, which needs `libc` or `rustix` as a direct dependency of our crate (both already in
  the engine's tree, MIT/Apache-2.0). Accept that dependency, or prefer a log hook in our crates.
- **Rule 7 and sourced files (finding 41):** add "sourced files: `# shellcheck shell=bash`, an
  SPDX line and what they set; no shebang or `set`" to rule 7 (recommended), or leave it.
- **`Aligned` in the upstream series:** about 240 lines of 0006 with no caller in the engine
  (D3). Keep it, or move it to `tools/block-source` before the series is offered upstream.
- Still open from before: minSdk set in `android-ndk.sh` (finding 25, choices.md); the new
  engine dependencies with the pin (licences.md); AGP's Kotlin Gradle plugin held at 2.5.0; the
  app crashes if the library does not load; Gradle scripts in Kotlin DSL; "flushes are counted"
  partly met; the B11 contract change; upstream bug (`format` with a passphrase skips
  `--source`); G15 before any publication; G2.

## State: session goal4-fix-j stopped by the usage limit, mid-way
- **Committed:**
  - 3a3467b: patches 0006, 0007, 0009 re-exported from fixups in the clone (findings 43, 44,
    46): no SAFETY comments, no name-restating doc comments (`block_size`, `blocks`, `inner`,
    `IoCause`, `Submitted::Failed`, `source`); `SourceError::Geometry { size, block_size }`
    (EINVAL, "bad geometry: 0 bytes in blocks of 512") from `check_geometry` and
    `Aligned::new`; `empty_preflush` a local in `submit`. 0001-0005 and 0008 byte-identical.
    tools/block-source's empty-file test checks the new error; choices.md records it.
  - 4fc8739: `tools/seccomp-probe/app/AndroidManifest.xml` SPDX `GPL-2.0-only` (not run).
- **Uncommitted:** nothing (`git status` clean apart from `tools/target/`; the clone is clean
  and matches patches/).
- **Ran (dev container, this session, before the commits):** `cargo test --locked -p
  bcachefs-kernel block_source` 17 passed; `cd tools && cargo test --locked` all passed
  (block-source 9); `scripts/apply-patches.sh` "already has the 9 patch(es)"; the 9 patches
  applied with `git am` from scratch on 66f0d49 in a temporary worktree, tree identical.
- **Not run:** `scripts/lint.sh`, `scripts/ci.sh`, `scripts/docs-check.sh` on the final HEAD.
- **Not done:** findings 43, 44, 46 not yet marked fixed in docs/agents/review-goal4.md.

## Exact next step
1. Run `scripts/lint.sh`, then `scripts/ci.sh > /var/tmp/abfs/logs/ci-goal4-fix-j.log 2>&1`
   (background, wait), then `scripts/docs-check.sh`; record the results here.
2. Mark findings 43, 44, 46 fixed in docs/agents/review-goal4.md (3a3467b) and update its
   open counts; commit with this file.
3. Then session E, finding 18 android-logging: needs the owner's answer above (stderr vs logcat,
   crate vs raw extern). Session K (finding 45) only when the series is offered upstream. The
   tablet runs (d927972, 0c4b277, seccomp-probe changes) only when the owner asks.
