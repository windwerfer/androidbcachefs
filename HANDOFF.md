# HANDOFF

Current state only, at most 60 lines (AGENTS.md section 10). History is in
[docs/agents/devlog.md](docs/agents/devlog.md).

## State: session g34-lock-patch stopped by the usage watchdog; the work is committed, gates not run
G34 is closed in the commits. The full gate set was not run before the stop.

- **Commits:** 32b4a42 (decisions.md: owner decision 2026-12-21, lock patch), 67459e6 (new
  `patches/0010-Cargo.lock-ctutils-0.4.4-rustix-1.1.6-serde_json-1.0.patch`: in
  `bcachefs-tools/Cargo.lock` only those three entries change, 12 lines, accepted by
  `cargo metadata --locked`; `tools/Cargo.lock` the same ctutils and rustix, it has no
  serde_json; the android-build.md pin-move step says how to redo 0010), 31e238e (the ignores
  dropped from `tools/deny.toml` and `.github/workflows/audit.yml`; G34 closed in gaps.md; a
  works.md CI row).
- **What ran (dev container, 2026-12-21):** `scripts/tools-sync.sh` ok (109 engine packages);
  the 10 patches applied on 66f0d49 in a scratch worktree give the same tree as
  `bcachefs-tools/` HEAD; `apply-patches.sh` "already has the 10 patch(es)";
  `cargo audit` on both lockfiles, with no ignore: exit 0, warnings only (unmaintained paste and
  chrono, yanked clipboard-win; log `/var/tmp/abfs/logs/g34-audit.log`);
  `cargo deny` 0.22.3 (`/var/tmp/abfs/ci-tools/bin`) on `tools/`: exit 0, "advisories ok, bans ok,
  licenses ok, sources ok" (log `g34-deny.log`). No advisory needed a new ignore.
- **Not run:** lint.sh, `cargo test --workspace` in tools/, android-check.sh, android-build.sh,
  host-smoke.sh, ci.sh. docs-check.sh ok on the bookkeeping commit. Nothing on
  the tablet.
- **Uncommitted:** nothing (only the untracked `tools/target/`).

## Exact next step
Run the gates on 31e238e: `scripts/lint.sh`; `cd tools && cargo test --workspace --locked`;
`scripts/android-check.sh` and `scripts/android-build.sh` and `scripts/host-smoke.sh` (background,
logs in `/var/tmp/abfs/logs/`); `scripts/docs-check.sh`; then `scripts/ci.sh` if time allows.
Record the results in works.md (the 66f0d49 pin row still says "9 patches"; update it once the
gates have run on 10) and in this file. Then the owner pushes; after that comes the post-Goal-5
work (minimal GUI, G27, G30).

## For the owner
- G34: the lock patch is 0010, the hosted audit ignores nothing now. A pin move must redo or drop
  0010 (android-build.md, *Moving the upstream pin*, step 2).
- Java growth (no new file, E8, session A): `ProxyRead` keeps a handle, `onRelease` calls a new
  native `Provider.release`; `Provider.open` returns `long[]`; `openDocument` releases on failure.
- Java growth (no new file, session F): `UsbVolumes.openDevice` +5 lines (a `finally`),
  debug-only `ProviderCheck` +14 (`remove`).
- Goal 5 was checked counting finding 9 (`known` keeps every listed entry) as settled without a
  gap, as the review said. Say if you want a gap for it.
- A tree URI rooted at a directory holding a symlink to a directory elsewhere does not hold the
  target (Q2 = a): tapping the link inside such a tree gets `SecurityException`.
- **Two suppression reasons differ from the brief** (choices.md 2026-12-20, session g5-s10).
- Engine jobs need `ubuntu-26.04` (upstream's `format` refuses 24.04's libblkid).
