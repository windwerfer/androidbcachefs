# HANDOFF

Current state only, at most 60 lines (AGENTS.md section 10). History is in
[docs/agents/devlog.md](docs/agents/devlog.md).

## State: session g5-fix-g33 done (review-goal5 session B, finding 2, G33 closed)
Owner Q2 = (a) and Q3 (2026-12-21), recorded in decisions.md. The row of a symlink to a directory
carries the target directory's id (`UUID:subvol:target_inum`) under the link's name with
`MIME_TYPE_DIR`, so it opens and lists; `isChild` answers by the target's own directories. A
symlink to a regular file keeps its own id (choices.md). Broken, escaping, absolute and looping
symlinks stay left out.

- **Commits:** 9a559b2 (`registry.rs` row, `resolve.rs` unit tests), 8b8f26a (decisions Q2/Q3,
  documents-provider, gaps G33 closed, review finding 2, choices), 70646fa (`make-test-image.sh
  --kind links`, host-smoke `kind links`, image test `check_links`), then works/HANDOFF/devlog.
- **Gates (dev container, 2026-12-21, code at 9a559b2 with the test of 70646fa):** lint.sh exit 0;
  `cargo test --workspace` in tools/ 158 passed, 2 ignored; host-smoke.sh exit 0 (`app: links: ok:
  19 documents`, the links walk 24 entries by file and USB 512/4096); android-check.sh exit 0;
  android-build.sh exit 0 (Android lint no issues); docs-check ok. The image test fails with G33's
  `NotADirectory` when the row fix is reverted (checked, then restored). `cargo llvm-cov` not run:
  the one changed line of `registry.rs` runs in the image test. Nothing on the tablet.
- The tablet's trees (smoke image root, the owner's stick) have no symlink to a directory;
  `usb-provider-smoke.sh`'s `provider_view` and `ProviderCheck` do not expand one (choices.md).

## Exact next step
Session F, `g5-fix-java-docs` (review-goal5 findings 24-26). Then the goal 5 checkmark and G26
closure, then the G34 lock patch (approved: ctutils 0.4.4, rustix 1.1.6, serde_json 1.0.157 in
`patches/`). Worth a `usb-provider-smoke.sh --phase image` run on the tablet if a brief says so
(the `Provider.release` path of session A runs only there).

## For the owner
- Java growth (no new file, E8, session A): `ProxyRead` keeps a handle, `onRelease` calls a new
  native `Provider.release`; `Provider.open` returns `long[]`; `openDocument` releases on failure.
- A tree URI rooted at a directory holding a symlink to a directory elsewhere does not hold the
  target (Q2 = a, as review-goal5 said): tapping the link inside such a tree gets
  `SecurityException`. From the volume's root it opens.
- **Two suppression reasons differ from the brief** (choices.md 2026-12-20, session g5-s10):
  S7688 suppressed as a style preference; e4 may never match. Say if you prefer `[[` conversion.
- Engine jobs need `ubuntu-26.04` (upstream's `format` refuses 24.04's libblkid).
