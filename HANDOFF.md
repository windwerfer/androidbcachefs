# HANDOFF

Current state only, at most 60 lines (AGENTS.md section 10). History is in
[docs/agents/devlog.md](docs/agents/devlog.md).

## State: session g5-fix-errno-jni (done)
Brief: review-goal5 fix session E, findings 6 and 11-14; no owner decision needed.

- **Done:** 6 `errno_kind` and `ErrnoException`'s `EIO` from the engine's `Errno::X.get()`, the
  redundant `EIO` arm gone, the test over every arm and every `SourceError` (b245a7d). 13
  `jni.rs`'s module doc points to jni-boundary.md's calls table (30369cd). 11 a failed throw is
  logged with its reason (de664a0). 12 `rust_string`'s caller names the kind: document ids
  `NotFound`, the app's own arguments `Internal`, mode and projection `Unsupported` (5766245). 14
  `usbfs_kind` and `init_kind` out of `open_usb`, every arm tested, `open_usb` on regular files
  and a directory (eed0b92). All marked in [review-goal5](docs/agents/review-goal5.md);
  choices.md has this session's two choices.
- **Gates (here, 2026-12-21, at eed0b92):** lint.sh ok; `cargo test` in tools/ 154 passed, 2
  ignored; android-check.sh exit 0; docs-check ok. `cargo llvm-cov` on abfs-app: one changed line
  not hit (`open_usb`'s `init_kind` closure: it needs a usbfs device). ci.sh not run as a whole;
  host-smoke and android-build not run (no change to the image path or the Java). Nothing on the
  tablet.
- ROADMAP goal 5 is **not** checked and G26 stays open (E13: after fix session A).

## Owner answers (2026-12-21), not yet in decisions.md
The owner confirmed these on 2026-12-21; the session that implements each records it in
decisions.md (owner entries) with the contract lines it changes:
- **Q1 = (b):** stable document ids (Total Commander keeps them); `Provider.open` returns a file
  handle that `Provider.read` takes, freed by a new `release` call from `ProxyRead.onRelease`
  (jni-boundary change, more JNI and Java: list the Java growth here for the owner).
- **Q2 = (a), before the goal 5 checkmark:** a symlink to a directory's row carries the target
  directory's document id under the link's name; `isChild` by the target's real parents (G33).
- **Q3:** refuse multi-configuration devices (done in session D).
- **G34 approved:** a lock patch in `patches/` (ctutils 0.4.4, rustix 1.1.6, serde_json 1.0.157).

## Exact next step
1. Next session: `g5-fix-replug` (review-goal5 session A, findings 1 and 27) with Q1 = option
   (b): the open handle in jni-boundary.md and documents-provider.md, `release` in
   `ProxyRead.onRelease`, the image test closes and reopens the same image and checks that a
   handle of the first open fails and the new one reads.
2. After A: ROADMAP goal 5 checkmark and G26 closed (E13) once B is done too (Q2: before the
   checkmark). Then B (`g5-fix-g33`, Q2 = a), F (`g5-fix-java-docs`), and the G34 lock patch.

## For the owner
- **Two suppression reasons differ from the brief** (choices.md 2026-12-20, session g5-s10):
  S7688 suppressed as a style preference; e4 may never match. Say if you prefer `[[` conversion.
- Engine jobs need `ubuntu-26.04` (upstream's `format` refuses 24.04's libblkid).
