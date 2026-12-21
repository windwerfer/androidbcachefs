# HANDOFF

Current state only, at most 60 lines (AGENTS.md section 10). History is in
[docs/agents/devlog.md](docs/agents/devlog.md).

## State: session g5-fix-replug (stopped by the usage-limit watchdog, half done)
Brief: review-goal5 fix session A, findings 1 and 27, owner Q1 = (b) (2026-12-21): stable ids
`UUID:subvol:inum`; `Provider.open` returns a handle bound to the current open of the volume,
`Provider.read` takes it, a new `release` frees it from `ProxyRead.onRelease`; after the volume
closes every handle of that open fails for good, also after replug; a new open of the same id works.

- **Committed this session:** nothing (no code commit; this HANDOFF and the devlog line only).
- **Uncommitted, half done (does not compile yet):** `tools/app/rust/src/registry.rs`: `Open.serial`
  (per-process open counter `Registry.opens`), `Handle { serial, inum }`, `Opened { handle, size }`,
  `Registry::open_document(id)`, `release(handle)`, `read(handle, offset, len)` (`NotFound` for a
  handle not open, `Gone` "its volume was closed; open the document again" when no volume has its
  serial), `on` split into `on` + `on_volume(i, inum, f)`, `not_open`; `size(id)` removed; unit
  tests `a_handle_not_open_is_refused`, `a_handle_fails_for_good_once_its_volume_closed`,
  `a_locked_volume_needs_a_key` uses `open_document`. Handles stay in the map until `release`
  (not dropped on close), so a stale read says `Gone`, not `NotFound`.
- Gates: none run this session. Nothing on the tablet.

## Exact next step (continue from the tree as it is)
1. `api.rs`: `open(id, mode) -> Result<Opened>` via `r.open_document`; `read(handle: u64, ..)`;
   new `release(handle: u64) -> Result<()>`. Run `cargo test -p abfs-app` in `tools/`.
2. `tests/image.rs`: `read_whole` opens a handle, reads, checks a read past the end is empty,
   releases, then read and second release are `NotFound`; `check_unplugged` reads through a handle
   (Gone) and releases; new `check_reopen`: open smoke.img, handle h1 on a file, close, reopen the
   same image, h1 fails (`Gone`), `api::open` of the same id reads the tree's bytes, unknown
   handles (0, `u64::MAX`) refused, release h1 and the new handle. Update the module doc.
3. `jni.rs`: `Provider.open(String id, String mode): long[]` `{handle, size}` (NewLongArray);
   `Provider.read(long handle, long offset, int size, byte[] data)`; `Provider.release(long
   handle)`, void, throws nothing, logs. `scripts/android-build.sh` `APP_EXPORTS` + `_release`.
4. Java (E8, minimal): `ProxyRead(long handle, long size)`, `onRead` passes the handle,
   `onRelease` calls `Provider.release`; `Provider.openDocument` gets `StorageManager` before the
   native open and releases the handle when `openProxyFileDescriptor` throws.
5. Docs: decisions.md owner entry Q1 = (b) (reason: Total Commander keeps ids across replug and
   app restart); jni-boundary.md (*What crosses*, *The calls*: open/read/release, *Ownership*:
   handles) and documents-provider.md (*Documents*: ids stable across replug; *Failure*: open
   descriptors of a closed open fail for good, a new open works), revision rows; review-goal5
   findings 1 and 27 marked; choices.md (stale handle is `Gone`; handles kept until release).
6. Gates: lint.sh, `cargo test` in tools/, android-check.sh, android-build.sh, host-smoke.sh (the
   image test), docs-check.sh. Then session B `g5-fix-g33` (Q2 = a) before the goal 5 checkmark.

## Owner answers (2026-12-21), not yet in decisions.md
- **Q1 = (b):** as above (this session records it).
- **Q2 = (a), before the goal 5 checkmark:** a symlink to a directory's row carries the target
  directory's document id under the link's name; `isChild` by the target's real parents (G33).
- **Q3:** refuse multi-configuration devices (done in session D).
- **G34 approved:** a lock patch in `patches/` (ctutils 0.4.4, rustix 1.1.6, serde_json 1.0.157).

## For the owner
- Java growth planned (no new file): `ProxyRead` keeps a handle, `onRelease` calls a new native
  `Provider.release`; `Provider.open` returns `long[]`.
- **Two suppression reasons differ from the brief** (choices.md 2026-12-20, session g5-s10):
  S7688 suppressed as a style preference; e4 may never match. Say if you prefer `[[` conversion.
- Engine jobs need `ubuntu-26.04` (upstream's `format` refuses 24.04's libblkid).
