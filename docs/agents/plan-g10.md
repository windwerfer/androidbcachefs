# Plan G10: the engine reads through a block source (roadmap goal 2, second half)

> **Status:** S1 (0006), S2 (0007), S3 (0008, `tools/block-source`) and S4 (`FileSource::from_fd` on Android) built; S4 proved on the tablet 2026-12-19 at ccaa4a1 · **Written:** 2026-12-17 (session plan-g10) ·
> **Pin:** `11c35f7` · **Gap:** [G10](../gaps.md) · **Contract:** [block-source](../contracts/block-source.md)

Goal: the engine opens a filesystem from a caller-supplied, read-only `BlockSource` instead of
opening a path itself (`open_by_path`). Today host-smoke hands the engine a path and Android hands
it `/proc/self/fd/N`; USB (goal 5) has no path at all. Line numbers below are at the pin
(`git show 11c35f7:<file>`), not in the patched checkout.

## Decisions for the owner

Each is needed before the session named. Recommendation first.

| # | Question | Recommendation | Alternative | Needed by |
|---|---|---|---|---|
| D1 | **Contract change.** block-source.md says "every operation returns a `Result`". `size` and `logical_block_size` are fixed for the source's life; the engine's `capacity()` and `logical_block_size()` are infallible. | Size and block size are plain values, checked once by the constructor (which returns the `Result`). Only `read_at` returns a `Result`. | Both return `Result`; the hook turns an error into capacity 0 (the engine then refuses the device as too small). | S1 |
| D2 | **Contract change.** The contract lists `close` as an operation. A source is shared (`Arc`, the superblock retry opens it twice), so an explicit close cannot be called by one holder. | `close` is `Drop` only: the last holder's drop releases the file or USB interface; a release error is logged by the source, not returned. | A `close(&self) -> Result` that marks the source closed (later reads fail `Gone`). | S1 |
| D3 | Where the trait and the bio translation live. | New upstream files `os/block_source/` in our patch series (shared by any user-space backend, Linux or not); our sources (`FileSource`, later USB) in our own crate `tools/block-source`. | Trait in our crate, only a callback hook upstream: smaller patch, but a non-Linux backend could not share the bio layer. | S1 |
| D4 | What an open asking `BLK_OPEN_WRITE` gets from a source. | `EACCES`, as a write-protected device: the engine's own fallback (`fs/sb/io.rs:1437-1443`) then retries read-only and sets `nochanges` when `read_only` is set. | `EROFS`: the open fails outright even with `read_only`. | S2 |
| D5 | `BlockDevice::fd()` (used by CLI commands only: `src/commands/dump.rs:541`, `image.rs:345`, `kill_btree_node.rs:265`, `src/wrappers/sb_display.rs:42`) has no descriptor for a source-backed device. | Keep the signature; on a source-backed device it panics with a named invariant ("a device opened by path"). Only by-path opens reach those commands. Engine code never calls it for a source. | `fd() -> Option<BorrowedFd>`: four more patched call sites in `src/`, a larger diff. | S2 |
| D6 | A flush bio (or a `REQ_PREFLUSH`/`REQ_FUA` flag) on a source. | Completes as success with no source call: nothing was written, so there is nothing to flush. Writes, discards and every other op fail. | Flush fails too: stricter, but an engine flush at exit would turn into an error (whether one is sent with `nochanges` is not measured). | S2 |
| D7 | How `FileSource` gets a read-only handle from an Android descriptor. | Reopen `/proc/self/fd/N` with `std::fs::File::open` (`O_RDONLY`, std only, the same open the tablet ran in goal 3); the caller's descriptor is untouched. | `dup` + `fcntl(F_GETFL)`: needs `libc` or `rustix` as a direct dependency of our crate (section 1.6 question). | S4 |
| D8 | **Contract text.** block-source.md *Read-only* says `nochanges` opens the image `O_RDONLY` and names `read_image`. Through the trait the engine opens nothing; the constructor becomes `open_engine`. | Update the section in S3 as a factual correction, with the layers of section 5 below. | Leave it until goal 5. | S3 |
| D9 | The engine is also built as a kernel module from the same `fs/` files; no gate of ours builds it. | The `Source` arm is `#[cfg(not(kernel))]`; the kernel build is not checked until the hook is offered upstream (G10 direction, decision 2026-12-16). | Add a kernel build gate now (needs kernel headers; not set up). | S3 |

## 1. Call graph at 11c35f7

**Our callers** (this repository, today):

- `tools/smoke-walk/src/lib.rs:240` `read_image(image, passphrase, visit)`: sets `read_only` and
  `nochanges` (`:243-244`), then `passphrase_key` (`:230`) which calls `read_super(dev, opts, None)`
  (`:231`), then `OpenFs::open([dev])` (`:248`), then `check_image_fds_read_only` (`:197`).
- `tools/android-smoke/rust/src/lib.rs:86` `read_image(fd)` builds the path `/proc/self/fd/{fd}`
  (`:89`) and calls the above.

**Open, `fs/fs.rs`:** `OpenFs::open` `:1048` → `claim` `:1054` (with `Holder::new()`, `:1050`) →
`claim_to` `:1065` → per device `read_super_to(path, opts, Some(holder), out)` `:1073` →
`filter_dead` `:1075`; then `Claimed::open` `:1114` → `open_keeping` `:1124` → `open_to` `:1131`
→ `alloc(sbs, ...)` `:1138`; `register` `:899` (keys on the UUID, and only for multi-device:
`fs/init/registry.rs:263`, so device number 0 does not collide). Each `SbHandle` is attached by
`attach_bdev` (`fs/init/dev.rs:969`): `blkdev::capacity` `:981`, `to_text` `:997`, `blkdev::dev` `:998`.

**Superblock, `fs/sb/io.rs`:** `read_super` `:1565` → `read_super_to` `:1536` (prints
`path.to_bytes()` `:1546`) → `read_super_err` `:1523` (loops while
`EINTR_sb_read_buffered_instead`, `:1527`) → `read_super_and_backups` `:1404`:

| Line | What |
|---|---|
| `:1409` | `io.mode = BLK_OPEN_READ` |
| `:1414-1415` | `sb_name` from the path's bytes (the device's name in messages, `SbIo::name` `:1095`) |
| `:1417` | `open_buffered` (`:1378`): `BLK_OPEN_BUFFERED` unless `direct_io` |
| `:1418-1423` | `BLK_OPEN_EXCL` unless `noexcl`; **`BLK_OPEN_WRITE` unless `nochanges`** |
| `:1425-1434` | the `open` closure → **`open_by_path(path, mode, holder, ops)` `:1433`** |
| `:1437-1443` | `EACCES` and `read_only`: retry without `BLK_OPEN_WRITE`, set `nochanges` |
| `:1462-1464` | `s_bdev_file = Some(file)`; `sb.dev().bdev` set |
| `:1468` | `read_buf` `:1125`: buffer at least `logical_block_size` (`:1127`) |
| `:1474`, `:1480` | `read_one_super` `:1252` → `SbIo::read` `:1223` → `remap_read(..).submit_wait(bdev, sector)` `:1226` |
| `:1485`, `:1492-1493` | `read_backup_supers` `:1321`, `read_layout_sector` `:1298` |
| `:1500-1507` | `logical_block_size` vs the filesystem block: retry buffered (`buffered_instead` `:1391`) |
| `:1512-1517` | **only with `BLK_OPEN_WRITE`:** `rewrite_primary_super` `:1364` → `write_fua` `:1231` |

Also: `read_super_silent` `:1578`; `SbIo` drop closes the file `:1066-1075`; `SbIo::bdev` `:1100`;
`realloc` `:1107-1121` (block size `:1119`); `SbIos::write`/`read` `:2146-2160` (runtime,
gathered). Our `passphrase_key` reaches `open_by_path` by the same chain from `read_super`.

**Block layer, `os/linux_user/blkdev.rs`:** `BlockDevice { name, dev, fd: OwnedFd, kobj }`
`:28-33`; `fd()` `:36`; `fstat` `:40`; `BdevFile` `:47`, its drop `fdatasync` `:56-60`; `open_flags`
`:70-87`; `open_by_path` `:91-106` (`dev_t` from `st_rdev`, 0 for a file, `:102`; `kobj` zeroed
`:104`); `dev` `:109`; `ToText` (the last path component) `:114-118`; `kobj` `:121`; `lookup`
`:126-128` (always `EINVAL`); `size` `:136`; `is_rotational` `:146`; `capacity` `:152`;
`logical_block_size` `:158` (a file's `st_blksize`, `:161`); `max_discard_sectors` `:168` (0);
`issue_discard` `:174` (no-op); `rotational` `:180`; `invalidate` `:185`; `bio_set_dev` `:188`;
`bio_bdev` `:196`; `init` `:219`; `complete` `:277`; `iovecs` `:290-296`; **`submit_bio` `:303`**
→ `submit_ring` `:310` or `submit_sync` `:381` (`preadv` `:400`).

**Bios reaching `submit_bio`:** `os/bio/mod.rs` `aim` `:321` (`bio_set_dev` `:324`), `submit`
`:694` (`:700`), `submit_wait` `:686`/`:771`, `submit_gathered` `:782` (`:793`);
`os/bio/owned.rs:452`, `:495`. Segments: `Bio::from_raw` `os/bio/mod.rs:374`, `range` `:393`,
`with_mapped` `os/bio/iter.rs:381`. Completion: `os/linux_user/bio.rs:68` `endio`. The device
pointer: `os/linux_user/c.rs:160` `bi_bdev`.

**Other users of `blkdev` on a read-only open:** `fs/init/dev.rs:593` `SbHandle::bdev`; `:672`,
`:696` `kobj` (skipped: userspace is never in sysfs, `:668`, `:682`); `:908-918` `read_identity`
(`/sys/dev/block/{dev}/...`: fails quietly for 0, as for an image file today); `:1740`, `:2008`
`capacity`; `fs/sb/members.rs:1318` `rotational`; `fs/alloc/discard.rs:500`,
`fs/journal/reclaim.rs:412-413` (no discard: `max_discard_sectors` is 0);
`fs/util/printbuf.rs:695` `ToText`; `os/linux_user/shrinker.rs:176` `blkdev::init`.

**Not on this path:** `lookup` is called only by `registry::devs` (`fs/init/registry.rs:66`), from
`fs/posix/check.rs:995` and the kernel's `fs/vfs/fs_type.rs:393`; `read_super` by path at
`fs/init/dev.rs:1465`, `:1604` (adding or onlining a device at runtime); the CLI's `fd()` users
(D5); `src/device_scan.rs` (path scan).

**Upstream since the pin** (the canary's clone of 66f0d49 in `$ABFS/canary`, read only):
`os/linux_user/blkdev.rs` is unchanged; `fs/sb/io.rs` changed in 622 lines, but
`read_super_and_backups` has the same shape (`open_by_path` at `:1417`; `Opts` is now
`OptsGiven` in the signatures); `fs/fs.rs` `claim_to` the same (`:1075`, `:1083`);
`os/linux_user/mod.rs` gained an `iattr` line.

## 2. Trait and error model

**Placement** (D3): a new module directory, included by the user-space `os` tree as `bio` already
is (`os/linux_user/mod.rs:5-6`), with one line after `pub mod blkdev;` (`:7`):
`#[path = "../block_source/mod.rs"] pub mod block_source;`. Public path
`bcachefs_kernel::os::block_source`. Nothing in it lives under `os/linux_user`.

| File | Holds | Depends on |
|---|---|---|
| `os/block_source/mod.rs` | `BlockSource`, `SourceError`, `errno()`, `check_range`, `check_geometry`, `NamedSource` | `core`, `alloc`, `crate::util::errno::Errno`, `crate::util::alloc::Arc` |
| `os/block_source/aligned.rs` | `BlockRead`, `Aligned<R>`: byte ranges from whole blocks | `core`, `alloc` |
| `os/block_source/bio.rs` | `submit(bio, source)`: a `c::bio` read by `read_at` | `crate::c` (the bio's shape), `crate::os::bio` |

No `libc`, `rustix` or `std::os::unix` in any of them: a non-Linux user-space backend that
implements the same `blkdev` free functions includes the directory unchanged.

```rust
/// Where the engine's bytes come from: read-only, nothing but reads.
pub trait BlockSource: Send + Sync {
    /// Its length in bytes: fixed, checked when it was made (D1).
    fn size(&self) -> u64;
    /// Its logical block in bytes: a power of two, at least 512, checked when it was made.
    fn logical_block_size(&self) -> u32;
    /// @buf filled from byte @offset, whole, or an error: any offset, any length.
    fn read_at(&self, offset: u64, buf: &mut [u8]) -> Result<(), SourceError>;
}
// close: Drop of the last holder (D2). No write, flush, discard or ioctl.

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceError {
    OutOfRange { offset: u64, len: u64, size: u64 },
    Io(IoCause),
    Gone,
    Timeout,
    Refused,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IoCause {
    Os(i32),                              // the OS error number
    Sense { key: u8, asc: u8, ascq: u8 }, // SCSI sense data (goal 5)
    Short { done: u64 },                  // the medium ended before the range (a file that shrank)
    NoMemory,                             // a bounce buffer could not be had
}

/// The one errno mapping (block-source.md, Error model).
pub fn errno(e: &SourceError) -> Errno {
    match e {
        SourceError::OutOfRange { .. }          => Errno::EINVAL,
        SourceError::Io(_) | SourceError::Timeout => Errno::EIO,
        SourceError::Gone                       => Errno::ENODEV,
        SourceError::Refused                    => Errno::EACCES,
    }
}

/// [@offset, @offset + @len) inside @size: checked arithmetic, never wrapping.
pub fn check_range(size: u64, offset: u64, len: usize) -> Result<(), SourceError>;
/// A size and block size as a constructor must check them: block size a power of two >= 512,
/// size non-zero (a device's `blocks * block size` is the caller's `checked_mul`).
pub fn check_geometry(size: u64, block_size: u32) -> Result<(), SourceError>;

/// A source and the name the engine prints for it (`fd:42`, `usb:1-1.2`).
pub struct NamedSource { pub name: CString, pub source: Arc<dyn BlockSource> }
```

`impl Display for SourceError` is the message the app shows; the engine sees only `errno()` (and,
under a bio, a block status). `Gone` stickiness, bounded retries and the USB allow-list are each
source's own (contract rules), tested in its crate.

**Shared alignment layer** (`aligned.rs`), for sources that read whole blocks only (USB, a raw
disk on another OS):

```rust
pub trait BlockRead: Send + Sync {
    fn block_size(&self) -> u32;
    fn blocks(&self) -> u64;
    fn max_blocks_per_read(&self) -> u32;          // the transfer limit
    /// Whole blocks from @lba; @buf's length is a multiple of the block size.
    fn read_blocks(&self, lba: u64, buf: &mut [u8]) -> Result<(), SourceError>;
}
pub struct Aligned<R> { inner: R, size: u64 }
impl<R: BlockRead> Aligned<R> { pub fn new(inner: R) -> Result<Self, SourceError> } // checked_mul, check_geometry
impl<R: BlockRead> BlockSource for Aligned<R> { /* see below */ }
```

`read_at`: `check_range`; a partial head block through a one-block bounce (allocated per call with
`try_reserve`, so no lock and no `std`); the aligned middle straight into the caller's buffer in
pieces of `max_blocks_per_read`; a partial tail through the bounce. `FileSource` does not need it
(`pread` reads any range).

## 3. Engine entry point

New, next to the old ones; **no public signature changes**, so upstream's CLI, mount and fsck
callers compile untouched:

```rust
// fs/sb/io.rs
pub enum DevRef<'a> {
    Path(&'a CStr),
    #[cfg(not(kernel))]
    Source(&'a NamedSource),
}
impl DevRef<'_> { pub fn name(&self) -> &CStr }   // the path, or the source's name

pub fn read_super_dev(dev: DevRef<'_>, opts: &mut Opts, holder: Option<&Arc<Holder>>) -> Result<SbHandle, BchError>;
pub fn read_super(path: &CStr, ...) /* unchanged: read_super_dev(DevRef::Path(path), ...) */;
// read_super_to, read_super_err, read_super_and_backups take DevRef inside;
// read_super_and_backups uses dev.name() at :1414 and, at :1433:
//     match dev { DevRef::Path(p) => open_by_path(p, mode, holder.cast(), ops),
//                 #[cfg(not(kernel))] DevRef::Source(s) => blkdev::open_source(s, mode) }

// fs/fs.rs
impl OpenFs {
    pub fn open_devs<'a>(devs: impl ExactSizeIterator<Item = DevRef<'a>>, opts: &mut Opts, key: Option<&Key>) -> Result<OpenFs, BchError>;
    pub fn claim_devs<'a>(devs: impl ExactSizeIterator<Item = DevRef<'a>>, opts: &mut Opts, holder: &Arc<Holder>) -> Result<Claimed, BchError>;
    // open / claim unchanged in signature: devs.map(DevRef::Path)
}
```

`blkdev::open_source(src: &NamedSource, mode) -> Result<BdevFile, Errno>` (in
`os/linux_user/blkdev.rs`): `BLK_OPEN_WRITE` in `mode` → `EACCES` (D4); geometry checked again →
`EINVAL`; `BLK_OPEN_EXCL` and the holder ignored (no claim to make; a caller that gives one source
to two opens gets two readers, harmless read-only); the device built as `open_by_path` builds it:

| Item | For a source |
|---|---|
| `dev_t` / `dev()` | 0, as a regular file's `st_rdev` today: `read_identity`'s sysfs reads fail quietly, the registry keys on the UUID |
| `lookup` | unchanged (`EINVAL`); not on this path, a source has no path |
| `kobj` | zeroed, as today; user space is never in sysfs |
| `ToText` / `sb_name` | the `NamedSource` name, in every engine message |
| `capacity` | `size() >> 9`; `logical_block_size` the source's; `rotational` false |

**Why `Arc`:** `read_super_err` reopens after `EINTR_sb_read_buffered_instead`, and each
`SbHandle` holds its device until the filesystem exits; a source is opened more than once and
outlives the caller's stack frame. **Multi-device:** `open_devs` takes any number of `DevRef`s,
each its own source; nothing more is needed for a filesystem whose members are all supplied
(no device scan; `src/device_scan.rs` stays path-only).

## 4. Bio and alignment layer

`os/linux_user/blkdev.rs`: `fd: OwnedFd` becomes `io: Backing`, with
`enum Backing { Fd(OwnedFd), Source(Arc<dyn BlockSource>) }` and `BlockDevice::source()`. The fd
paths (`fstat`, `size`, ioctls, io_uring, `preadv`) are untouched and reached only for `Fd`;
`BdevFile`'s drop syncs only an `Fd`. `submit_bio` gains one branch before the ring/sync choice:

```rust
pub unsafe fn submit_bio(bio: *mut c::bio) {
    if let Some(src) = unsafe { bio_bdev(&*bio) }.and_then(BlockDevice::source) {
        return unsafe { super::block_source::bio::submit(bio, src) };
    }
    match RING.get().and_then(Option::as_ref) { /* as today */ }
}
```

`block_source::bio::submit(bio, src)` is synchronous: the endio runs before it returns, which
`submit_bio`'s contract allows (`blkdev.rs:298-299`) and which the Android build already does for
every IO (patch 0004: no io_uring).

| Op (`bi_opf & ((1 << REQ_OP_BITS) - 1)`) | Done |
|---|---|
| `READ` | `offset = bi_sector.checked_mul(512)`; `len = bi_iter.bi_size`; `check_range` first (out of range: `BLK_STS_IOERR`, no IO, nothing printed, as `blkdev.rs:407-419` keeps probes quiet). Segments by `Bio::from_raw(bio).range()` and `with_mapped`, as `iovecs()` walks them; their sum must equal `bi_size`. One segment: `read_at` into it. Several: one bounce of `bi_size` (`try_reserve`; failure `BLK_STS_IOERR`), one `read_at`, copied out, so a USB source sees one command per bio and no vectored operation is needed |
| `FLUSH`, flags `REQ_PREFLUSH`/`REQ_FUA` | nothing written, nothing to flush: success, no source call (D6) |
| `WRITE`, `DISCARD`, any other | `BLK_STS_IOERR`, no source call, printed once per device: "read-only source: op N refused" |

A `read_at` error sets `BLK_STS_IOERR` (the engine sees block status, as from any device; the
errno is `errno()`'s where a status is not the channel, at open) and calls
`crate::os::bio::sys::endio` (`os/linux_user/bio.rs:68`; `sys` is visible to all of `os`). The
source prints its kind and message (contract: retries visible in its log). The engine addresses
512-byte sectors only; any finer rounding (a 4096-byte USB block) is `Aligned`'s, below the trait.

```text
engine bio ─► blkdev::submit_bio ─► block_source::bio::submit ─► dyn BlockSource::read_at
                                                                   ├─ FileSource (pread, any range)
                                                                   └─ Aligned<R: BlockRead>
                                                                        └─ USB mass storage, raw disk
```

A non-Linux backend adds the same `Source` arm to its own `BlockDevice` and calls the same
`bio::submit`.

## 5. Read-only enforcement

1. **Types:** `BlockSource` and `BlockRead` have no write; USB builds only allow-listed commands.
2. **Open:** `open_source` refuses `BLK_OPEN_WRITE` (D4). If upstream code asks for it, it gets no
   device, or (with `read_only`) the engine's own fallback drops the write and sets `nochanges`.
3. **Bio:** a write or discard bio fails before any source call (section 4), so even a write the
   open let through could not reach a source.
4. **One constructor** (block-source.md): `tools/smoke-walk` gets `open_engine(devs: &[NamedSource],
   passphrase) -> Result<OpenFs>`, the only code that builds `Opts` (`read_only` + `nochanges`) and
   calls `read_super_dev` (for `passphrase_key`) and `OpenFs::open_devs`. `read_image` keeps its
   walk and calls it.
5. **Descriptors:** `FileSource` (our crate) opens with `std::fs::File::open` (`O_RDONLY |
   O_CLOEXEC`) a path or, for Android, `/proc/self/fd/N` (D7), and refuses anything but a regular
   file (no `/dev` node, AGENTS.md 1.2). `check_image_fds_read_only` stays: matched by the
   `(dev, ino)` that `FileSource::identity()` returns instead of a path, it sees `FileSource`'s own
   descriptor (and on Android the caller's) and still fails on any write-capable one. A USB source
   has no descriptor: the check does not apply, layers 1-3 carry it; `Visit::image_fd` is then not
   called and the walk reports the source kind instead.

## 6. Patch footprint

Three patches after 0005, one topic each, ordered so each applies to the patched file:

| Patch | Touches | Conflict surface |
|---|---|---|
| 0006 `os: block_source, a read-only byte source` | new `os/block_source/{mod,aligned,bio}.rs`; one line in `os/linux_user/mod.rs` after `:7` | new files have none; one context hunk (upstream's `iattr` line at 66f0d49 is elsewhere in the file) |
| 0007 `linux_user: blkdev reads from a BlockSource` | `blkdev.rs` `:28-43`, `:56-60`, new `open_source` after `:106`, `:152-164`, `:180-182`, `:303-308` | file unchanged upstream to 66f0d49; nearest series hunks are 0003's at `:320` and 0004's at `:220`, no overlap |
| 0008 `sb/io, fs: open devices given as sources` | `fs/sb/io.rs` `:1404-1434`, `:1523-1580`; `fs/fs.rs` `:1048-1077` | the one to redo on a pin move: at 66f0d49 the same signatures changed (`Opts` → `OptsGiven`), the structure did not |

`scripts/upstream-canary.sh` applies them like the others (`git am -3`); nothing in
`apply-patches.sh` or `export-patches.sh` changes. Rejected: no patch (`/proc/self/fd/N`, files
only, no USB); replacing `OwnedFd` by a source everywhere (touches the CLI's `fd()` users and
io_uring); a new crate in upstream's workspace (edits `Cargo.toml`, where 0001 already conflicts).

## 7. Implementation sessions

Each: its own commits (patch re-exported with `scripts/export-patches.sh`), docs in the same
commit, HANDOFF and devlog. Every session ends with `scripts/ci.sh` (background, log) exit 0.

| Session | Builds | Gate (besides `scripts/ci.sh`) |
|---|---|---|
| S1 | 0006: trait, error, `errno`, checks, `Aligned`, `bio::submit` (not yet called). Unit tests: `check_range` at `u64::MAX`, the `errno` table, `Aligned` head/middle/tail and transfer-limit splitting against a counting fake, `IoCause::NoMemory`. | `cd bcachefs-tools && cargo test --locked -p bcachefs-kernel block_source` (whether the crate's tests link on the host is not measured; if not, the tests move to `tools/block-source` on the public API) |
| S2 | 0007: `Backing`, `open_source`, `submit_bio` branch; no caller yet, so the by-path open is the regression check. | `scripts/host-smoke.sh` unchanged and passing; `scripts/android-check.sh` |
| S3 | 0008 + `tools/block-source` (`FileSource::open(path)`, `identity()`, unit tests: out of range, short file → `Io(Short)`, directory and `/dev/null` refused) + smoke-walk `open_engine` + host-smoke through `FileSource` for all four image kinds, hostile copies still failing with their named errors; a test that the manifest by path and by source agree on the smoke image; a fault source in tests (`Gone` mid-walk: an error, no panic; write bios counted, expected 0, flushes counted). Docs: block-source.md (D1, D2, D8), works.md, gaps G10, ROADMAP goal 2's trait line. | `scripts/host-smoke.sh`; `cargo test --locked` in `tools/` |
| S4 | Android through the trait: `tools/android-smoke/rust` `read_image(fd)` uses `FileSource::from_fd(fd)` (D7), the descriptor stays the caller's (jni-boundary.md). | `scripts/android-build.sh`; `scripts/android-smoke.sh` on the tablet only when the owner says so |

Goal 5 (USB) then adds `UsbSource: BlockRead` behind `Aligned` in `tools/block-source`, with its
own tests; no engine patch changes for it.

## Choices made here (not owner decisions)

- `FileSource` reports a 512-byte logical block (a file reads at any offset); today the engine
  sees `st_blksize` (4096) and retries buffered. Behaviour difference measured in S3.
- One `read_at` per bio (bounce for several segments) rather than one per segment.
- Names: a source is named by its caller (`fd:N`, later `usb:<bus>-<port>`); a path open keeps
  the last component, as today.
- Not measured: whether the engine sends a flush with `nochanges`; the largest `bi_size` a read
  bio carries (the bounce's size); any speed figure.
