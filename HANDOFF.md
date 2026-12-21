# HANDOFF

Current state only, at most 60 lines (AGENTS.md section 10). History is in
[docs/agents/devlog.md](docs/agents/devlog.md).

## State: session g5-fix-fs-read (done)
Brief: review-goal5 fix session C, findings 3, 4, 7, 8, 10, 15; no owner decision needed.

- **Done:** 3 `needs_passphrase` shared by `read_super` and `key_for`; a key-in-the-clear
  filesystem opens (`make-test-image.sh --kind encrypted` keeps `clear-key.img`; the app test
  reads it whole) (c1986f6). 4 `Volume::lookup`, symlink resolution reads one entry per component
  (9311b3d). 15 (5af9834), 7 (95cf115), 8 probe only after `Io` (738327d), 10 (7143b75); coverage
  tests (8b7f07c, f6dc337). 9 deferred, 16 recorded as **G35**, 17 in G20. All marked in
  [review-goal5](docs/agents/review-goal5.md).
- **Also fixed:** fs-read's unit tests crashed (SIGSEGV) in 19 of 60 runs: 4e8684d's `init` test
  left a harness thread registered with RCU; 0 of 200 after c7db388 (pitfalls.md).
- **Gates (here, 2026-12-21):** lint.sh ok; `cargo test` in tools/ 150 passed, 2 ignored;
  host-smoke.sh exit 0 at 8b7f07c; docs-check ok. `cargo llvm-cov`: 107 of 131 changed coverable
  lines hit (SonarCloud's own figure comes after the owner's push). ci.sh not run as a whole
  (android-check, android-build untouched). Nothing on the tablet.
- ROADMAP goal 5 is **not** checked and G26 stays open (E13: after fix session A).

## Exact next step
1. Next session: `g5-fix-usb` (review-goal5 group D: findings 5 (refuse a device with more than
   one configuration, no owner answer needed), 18-23), needs no owner answer; then E
   (`g5-fix-errno-jni`); A and B once Q1 and Q2 are answered; F last.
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
- **Q3 (finding 5):** refusing devices with more than one configuration needs no decision; asking
  the active one with `GET_CONFIGURATION` adds a control request to block-source layer 5. Say if
  you want that instead.
- **G34:** ctutils 0.4.2 (`RUSTSEC-2026-0385`) in both lockfiles, serde_json 1.0.150 upstream;
  the workflows ignore exactly these ids. Recommended: a lock patch in `patches/` (ctutils 0.4.4,
  rustix 1.1.6, serde_json 1.0.157).
- **Two suppression reasons differ from the brief** (choices.md 2026-12-20, session g5-s10):
  S7688 suppressed as a style preference; e4 may never match. Say if you prefer `[[` conversion.
- Engine jobs need `ubuntu-26.04` (upstream's `format` refuses 24.04's libblkid).
