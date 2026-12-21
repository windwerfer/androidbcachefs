# HANDOFF

Current state only, at most 60 lines (AGENTS.md section 10). History is in
[docs/agents/devlog.md](docs/agents/devlog.md).

## State: session g5-fix-usb (done)
Brief: review-goal5 fix session D, findings 5 and 18-23; no owner decision needed.

- **Done:** 5 `find_bot` refuses a device of more than one configuration
  (`DescriptorError::Configurations`, kind `Unsupported`; G31) (114408a). 18 `usb::os_error`,
  `TransferError::os_error` (6b08ffe, 450102a). 19 a deferred sense is acted on as before, the
  log says "deferred" (9a5d973). 20 `control_length` (91a7391). 21 two `unsafe` blocks (798429b).
  22 recorded in probes/usb.md *Limits* (df95136). 23 crate description and doc (4bcfd7e). All
  marked in [review-goal5](docs/agents/review-goal5.md); choices.md has this session's two choices.
- **Gates (here, 2026-12-21):** lint.sh ok and `cargo test` in tools/ 152 passed, 2 ignored, at
  450102a; android-check.sh exit 0 and host-smoke.sh exit 0 at 4bcfd7e (450102a adds a test
  only); docs-check ok. `cargo llvm-cov` (block-source and usb-sim): 41 of 47 changed coverable
  lines hit; the misses are device-only (`Usbfs::bulk`, `control`) or old rare error paths.
  ci.sh not run as a whole (android-build untouched). Nothing on the tablet.
- ROADMAP goal 5 is **not** checked and G26 stays open (E13: after fix session A).

## Exact next step
1. Next session: `g5-fix-errno-jni` (review-goal5 group E: findings 6, 11-14), needs no owner
   answer; then A and B once Q1 and Q2 are answered; F last.
2. After A: ROADMAP goal 5 checkmark and G26 closed (E13).

## For the owner
- **Q1 (finding 1, contract change):** how an old document's descriptor is told from a new open
  of the same filesystem. (a, recommended) an open generation in the document id,
  `UUID:GEN:subvol:inum`, ids of an earlier open `NotFound`; a line each in documents-provider.md
  and jni-boundary.md. (b) `Provider.open` returns a handle for `read`, freed by a new `release`
  from `ProxyRead.onRelease` (more JNI, more Java).
- **Q2 (finding 2, G33):** a symlink to a directory. (a, recommended) its row carries the target
  directory's id under the link's name (like a hard link; `isChild` by the target's real parents);
  (b) the link's id stands for the target in `children` and `isChild`; (c) leave such links out
  (changes E7). And: fix before the goal 5 checkmark, or right after it?
- **Q3 (finding 5):** done as the default: a device of more than one configuration is refused.
  Asking the active one with `GET_CONFIGURATION` would add a control request to block-source
  layer 5; say if you want that instead.
- **G34:** ctutils 0.4.2 (`RUSTSEC-2026-0385`) in both lockfiles, serde_json 1.0.150 upstream;
  the workflows ignore exactly these ids. Recommended: a lock patch in `patches/` (ctutils 0.4.4,
  rustix 1.1.6, serde_json 1.0.157).
- **Two suppression reasons differ from the brief** (choices.md 2026-12-20, session g5-s10):
  S7688 suppressed as a style preference; e4 may never match. Say if you prefer `[[` conversion.
- Engine jobs need `ubuntu-26.04` (upstream's `format` refuses 24.04's libblkid).
