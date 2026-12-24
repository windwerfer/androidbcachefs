# Block-source contract

> **Status:** draft · **Last updated:** 2026-12-24

A block source is where the engine's bytes come from. There are two:

| Source | Used by | Opens |
|---|---|---|
| Image file | host smoke test (roadmap goal 2), Android smoke test (goal 3) | a regular file, read-only |
| USB mass storage | the USB OTG MVP (goal 5) | a USB device through the Android USB host API: SCSI commands over USB bulk transfers, in Rust |

Both sit behind one Rust trait. Nothing above the trait knows which one it has.

The engine reads from a block source instead of opening a path itself through our patches 0006 to
0008 (`os/block_source/`, `blkdev::open_source`, `DevSpec` and `OpenFs::open_devs`; design in
[plan-g10](../agents/plan-g10.md), [gaps](../gaps.md) G10). Our sources live in `tools/block-source`
(`FileSource` today). This contract fixes what the trait promises.

## The trait

A block source offers exactly these operations:

1. **size:** the length in bytes. Fixed for the life of the source: a plain value, checked once by
   the source's constructor.
2. **logical block size:** in bytes, a power of two, at least 512: a plain value, checked once by
   the constructor.
3. **read at:** fill a buffer from a byte offset. The whole buffer is filled, or the call fails.
   A short read is never returned as success.

**Close** is the drop of the last holder (a source is shared: `Arc`): it releases the file or the
USB interface. A release error is logged by the source, not returned.

There is no write, no flush, no discard and no ioctl. Adding one is a contract change (README
rule 1) and against the read-only promise.

Rules:

- **Ranges are checked.** A read that starts or ends past `size` fails with `OutOfRange` before
  any IO. Arithmetic on offsets is checked, never wrapping.
- **Alignment is the source's job.** The caller may read any range; a source that can only read
  whole blocks (USB) reads the covering blocks and copies the part asked for.
- **Concurrency.** A source is `Send + Sync`. Reads from several threads at once are allowed; a
  source that cannot overlap them (one USB pipe) serializes them inside itself.
- **Sizes from the device are input.** A capacity or block size reported by a device is checked
  (non-zero, power-of-two block size, no overflow of `blocks * block size`) before it is used.

## Read-only

Through the trait the engine opens nothing itself. Read-only rests on these layers:

1. **Types:** the trait has no write. The USB source sends only commands that read the device or
   its state, from an allow-list kept in the source; a command that changes the medium is never
   built, so it cannot be sent by mistake.
2. **Open:** a device opened from a source with `BLK_OPEN_WRITE` gets `EACCES`; with `read_only`
   the engine's own fallback then opens it read-only and sets `nochanges`.
3. **Bio:** any bio but a read or a flush (`REQ_OP_FLUSH`, or an empty write with `REQ_PREFLUSH`,
   the engine's flush, D6) fails before the source is called, and is said once per device
   ("read-only source: op N refused"). A write with data is refused, `REQ_PREFLUSH` or not.
4. **One constructor:** every open of the engine goes through one function, never a second copy of
   the options: `open_devs` in `tools/fs-read` sets `read_only` and `nochanges` (no write asked
   of a device, nothing written back) and `norecovery` (the journal's keys are read, none is replayed,
   and no recovery pass runs: we see the disk as it is) and `errors=fix_safe` (every disk is read under the
   same one, whatever it has stored). For a filesystem not shut down whose journals take at most 64 MiB it also sets
   `read_entire_journal`, which keeps every journal entry ([gaps](../gaps.md) G38). It calls `read_super_dev` and
   `OpenFs::open_devs`; `open_engine` (sources) and `read_image` (a path, which the engine opens
   `O_RDONLY` with these options) both call it. After a walk the engine's own write counter
   (`io_done`) must be 0.
5. **Descriptors:** an image file is opened read-only (`O_RDONLY`, no `O_CREAT`), and only a
   regular file. Every descriptor on it is checked in `/proc/self/fdinfo`, matched by the file's
   device and inode. Neither source holds a write handle to anything the user owns. The USB
   source opens nothing itself: on a duplicate of the descriptor of Android's
   `UsbDeviceConnection` (usbfs) it reads the device's descriptors, unbinds the kernel's driver
   from the interface and claims it, then sends only bulk transfers carrying layer 1's
   allow-listed commands and the control requests of Bulk-Only (GET MAX LUN, reset, clear halt).

## Error model

A source's constructor and its *read at* return a `Result`. The error says which of these it is:

| Kind | Meaning | errno for the engine |
|---|---|---|
| `OutOfRange` | the range is outside the source | `EINVAL` |
| `Io` | the read failed; carries the OS error or the SCSI sense data | `EIO` |
| `Gone` | the file or the USB device is no longer there (unplugged) | `ENODEV` |
| `Timeout` | the device did not answer in time | `EIO` |
| `Refused` | the device or the system refused access (USB permission, SELinux) | `EACCES` |
| `Geometry` | the size, block size or transfer limit is not a source's | `EINVAL` |

- The errno mapping is in one function. The engine above sees only the errno; the app sees the kind
  and the message.
- **No panics.** No operation panics on any input or device answer.
- **Retries** are the source's own decision, bounded, and visible in its log. `Gone` is never
  retried.
- After `Gone`, every later call fails with `Gone`.

## Checks

- Host smoke test (goal 2): every image kind read through this trait (`FileSource`), the same
  manifest as by path, a source gone mid-walk a clean error (`scripts/host-smoke.sh`).
- Android smoke test (goal 3): the same in an app on the tablet, from a file.
- USB source on the host (goal 5): `UsbDisk` over a simulated BOT device (`tools/usb-sim`),
  every row of the recovery table (`usb_` tests); every image kind through
  `Aligned<UsbDisk<UsbSim>>` at 512 and 4096 bytes, only allow-listed commands, gone mid-walk a
  clean error, a walk with recoveries (`scripts/host-smoke.sh`).

## Revision history

| Date | Decision | Summary |
|---|---|---|
| 2026-12-24 | none: the brief (d3-fix) | Read-only layer 4: the open option `errors` ([gaps](../gaps.md) G39; factual) |
| 2026-12-24 | "how we write about bcachefs", "the notes on the engine are kept outside the repository" | Read-only layer 4: wording only |
| 2026-12-23 | none: the brief (engine patch 0021) | Read-only layer 4: why `read_entire_journal` is set (factual) |
| 2026-12-23 | plan-damage D1 | Read-only layer 4: the open options `norecovery` and `read_entire_journal`; the constructor is in `tools/fs-read` (factual) |
| 2026-12-20 | none: the brief (g5-s10-cleanup) | Read-only layer 5: the USB transport (factual) |
| 2026-12-20 | owner approved (plan-goal5 S3) | Checks: the USB source's host tests |
| 2026-12-19 | 2026-12-19 (owner, review-goal4 finding 44) | Error model: the `Geometry` kind |
| 2026-12-18 | 2026-12-17, D1, D2, D8 | Size and block size plain values, close is drop; Read-only in layers (factual correction); intro and Checks factual |
| 2026-12-17 | none: the brief (review R22), see HANDOFF "For the owner" | Read-only: it rests on one constructor |
| 2026-12-15 | "the contracts, first version" | First version |
