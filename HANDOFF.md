# HANDOFF

Current state only, at most 60 lines (AGENTS.md section 10). History is in
[docs/agents/devlog.md](docs/agents/devlog.md).

## State: session g5-fix-replug done (review-goal5 session A, findings 1 and 27)
Owner Q1 = (b) (2026-12-21), recorded in decisions.md: ids stay `UUID:subvol:inum`;
`Provider.open` returns `{handle, size}` bound to the volume's current open, `Provider.read` takes
the handle, `Provider.release` frees it from `ProxyRead.onRelease`; a handle of a closed open is
`Gone` (EIO) for good, also after replug; a new open of the same id reads.

- **Commits:** c23544b (registry, api, jni, image test `check_reopen`), d91469e (Java glue,
  android-build.sh export), 3a1629a (decisions, jni-boundary, documents-provider, review, choices),
  4180d97 (works, host-smoke comment).
- **Gates (dev container, 2026-12-21, at 3a1629a/4180d97):** lint.sh ok; `cargo test --workspace`
  in tools/ 156 passed, 2 ignored; android-check.sh exit 0; android-build.sh exit 0 (Android lint
  no issues; both libraries export `Provider_release`); host-smoke.sh exit 0 (`app: reopen: ok`);
  docs-check ok; `cargo llvm-cov` on abfs-app with the image test: 90 of 90 changed coverable
  lines of registry.rs and api.rs hit (jni.rs is excluded, Android only). Nothing on the tablet:
  the JNI and Java changes have not run on a device.

## Exact next step
Session B, `g5-fix-g33` (review-goal5 finding 2, owner Q2 = (a)), before the goal 5 checkmark.
Worth a `usb-provider-smoke.sh --phase image` run on the tablet after, if a brief says so (the
new `Provider.release` path runs only there).

## Owner answers (2026-12-21), Q2 and Q3 not yet in decisions.md
- **Q1 = (b):** recorded (decisions.md, 2026-12-21).
- **Q2 = (a), before the goal 5 checkmark:** a symlink to a directory's row carries the target
  directory's document id under the link's name; `isChild` by the target's real parents (G33).
- **Q3:** refuse multi-configuration devices (done in session D).
- **G34 approved:** a lock patch in `patches/` (ctutils 0.4.4, rustix 1.1.6, serde_json 1.0.157).

## For the owner
- Java growth (no new file, E8): `ProxyRead` keeps a handle, `onRelease` calls a new native
  `Provider.release`; `Provider.open` returns `long[]`; `openDocument` releases on failure.
- **Two suppression reasons differ from the brief** (choices.md 2026-12-20, session g5-s10):
  S7688 suppressed as a style preference; e4 may never match. Say if you prefer `[[` conversion.
- Engine jobs need `ubuntu-26.04` (upstream's `format` refuses 24.04's libblkid).
