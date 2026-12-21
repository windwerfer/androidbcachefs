# HANDOFF

Current state only, at most 60 lines (AGENTS.md section 10). History is in
[docs/agents/devlog.md](docs/agents/devlog.md).

## State: session g5-fix-java-docs done; goal 5 checked, G26 closed
Review-goal5 session F: findings 24-26 fixed. All 27 findings settled (fixed; 16 and 17 as G35
and G20; 9 and 22 as the findings asked), so ROADMAP goal 5 is checked with its evidence and G26
is closed.

- **Commits:** 47baa1d (24: `UsbVolumes.openDevice` closes the connection in a `finally` unless
  stored in `OPEN`), f1ec4de (25: `ProviderCheck` fails with "removing the last result" when an
  old manifest or result cannot be deleted), dda1933 (26: documents-provider *Checks* says root
  flags 18, revision row), 20f3a72 (review), c6dadb3 (ROADMAP goal 5, G26).
- **Gates (dev container, 2026-12-21, code at dda1933):** android-build.sh exit 0 (Android lint
  no issues, both APKs checked); lint.sh exit 0; `cargo test --workspace` in tools/ 158 passed,
  2 ignored; android-check.sh exit 0; host-smoke.sh exit 0; docs-check ok. `scripts/ci.sh` not
  run as a whole. Nothing on the tablet.
- **Coverage:** the changes are Java (no Java unit tests in this project; SonarCloud's coverage is
  `tools/` lcov only) and a document; no Rust changed, so no new Rust lines to cover.
- The fixes of sessions A (`Provider.release`) and B (symlinks to directories) have run on the
  host only; the tablet's last provider runs (2026-12-20) predate them.

## Exact next step
The G34 lock patch (owner approved): ctutils 0.4.4, rustix 1.1.6, serde_json 1.0.157 in
`bcachefs-tools/Cargo.lock` as a patch in `patches/` and the same in `tools/Cargo.lock`; then
remove the temporary ignores (`tools/deny.toml` `ignore`, `.github/workflows/audit.yml`
`--ignore RUSTSEC-2026-0385/-0486/-0649/-0650/-0659`) and close G34. Worth a
`usb-provider-smoke.sh --phase image` run on the tablet if a brief says so.

## For the owner
- Java growth (no new file, E8, session A): `ProxyRead` keeps a handle, `onRelease` calls a new
  native `Provider.release`; `Provider.open` returns `long[]`; `openDocument` releases on failure.
- Java growth (no new file, session F): `UsbVolumes.openDevice` +5 lines (a `finally`),
  debug-only `ProviderCheck` +14 (`remove`).
- Goal 5 checked counting finding 9 (`known` keeps every listed entry) as settled without a gap,
  as the review itself said (gap only once measured). Say if you want a gap for it.
- A tree URI rooted at a directory holding a symlink to a directory elsewhere does not hold the
  target (Q2 = a, as review-goal5 said): tapping the link inside such a tree gets
  `SecurityException`. From the volume's root it opens.
- **Two suppression reasons differ from the brief** (choices.md 2026-12-20, session g5-s10):
  S7688 suppressed as a style preference; e4 may never match. Say if you prefer `[[` conversion.
- Engine jobs need `ubuntu-26.04` (upstream's `format` refuses 24.04's libblkid).
