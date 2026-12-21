# HANDOFF

Current state only, at most 60 lines (AGENTS.md section 10). History is in
[docs/agents/devlog.md](docs/agents/devlog.md).

## State: session g5-review (done; review only)
Brief: plan-goal5 S10 (decision E13), the code-quality review of goal 5 at 1d83543, before goal 5
is checked and G26 closed. On 1d83543 the owner reports CI, Build and CodeQL green and SonarCloud's
quality gate green (80.6% new code coverage).

- **Done:** [docs/agents/review-goal5.md](docs/agents/review-goal5.md): 27 findings, **1 must, 5
  should, 21 nit**, six proposed fix sessions (C, D, E, A, B, F). No code, test, script or patch
  changed.
- **The must (finding 1):** a proxy descriptor reads by `UUID:subvol:inum` only; after unplug and
  replug of the same stick in one process, old descriptors read again, and may read another file
  if the stick was changed elsewhere (documents-provider *Failure*). Fix needs the owner (below).
- **Should:** G33 (finding 2, owner); `read_super` calls a key-in-the-clear filesystem locked though
  `key_for` would open it (3); symlink resolution reads a whole directory per path component (4);
  a multi-configuration device can get CBWs on another function's endpoint (5); hand-copied errno
  values in `error.rs` (6).
- **Gates (here, 2026-12-21):** docs-check ok; lint.sh ok (log `/var/tmp/abfs/logs/lint-g5-review.log`).
  ci.sh not run (no code changed). Nothing on the tablet.
- ROADMAP goal 5 is **not** checked and G26 stays open: the review recommends the checkmark after
  fix session A.

## Exact next step
1. The owner answers the questions below.
2. Next session: `g5-fix-fs-read` (review-goal5 group C: findings 3, 4, 7, 8, 10, 15), needs no
   owner answer; then D (`g5-fix-usb`), E (`g5-fix-errno-jni`); A and B once answered; F last.
   Each session marks its findings **Fixed** in review-goal5.md, as goal 4's did.
3. After A: ROADMAP goal 5 checkmark and G26 closed (E13).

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
