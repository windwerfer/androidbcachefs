# Block-source contract

> **Status:** draft · **Last updated:** 2026-12-17

A block source is where the engine's bytes come from. There are two:

| Source | Used by | Opens |
|---|---|---|
| Image file | host smoke test (roadmap goal 2), Android smoke test (goal 3) | a regular file, read-only |
| USB mass storage | the USB OTG MVP (goal 5) | a USB device through the Android USB host API: SCSI commands over USB bulk transfers, in Rust |

Both sit behind one Rust trait. Nothing above the trait knows which one it has.

How the engine is made to read from a block source instead of opening a path itself is not designed
yet (see [gaps](../gaps.md) G10). This contract fixes what the trait promises, whatever that hook
turns out to be.

## The trait

A block source offers exactly these operations:

1. **size:** the length in bytes. Fixed for the life of the source.
2. **logical block size:** in bytes, a power of two, at least 512.
3. **read at:** fill a buffer from a byte offset. The whole buffer is filled, or the call fails.
   A short read is never returned as success.
4. **close:** release the file or the USB interface. Dropping the source does the same.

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

- An image file is opened read-only (`O_RDONLY`, no `O_CREAT`); the engine is opened read-only too
  (no journal replay that writes back).
- The USB source sends only commands that read the device or its state, from an allow-list kept in
  the source. A command that changes the medium is never built, so it cannot be sent by mistake.
- Neither source holds a write handle to anything the user owns.
- Read-only rests on one constructor: today `read_image` in `tools/smoke-walk` sets `read_only` and
  `nochanges` before `OpenFs::open` (`read_only` alone opens the image `O_RDWR`, [gaps](../gaps.md)
  G10) and checks every descriptor on the image in `/proc/self/fdinfo`. Every open of the engine
  goes through one such function, never a second copy of the options.

## Error model

Every operation returns a `Result`. The error says which of these it is:

| Kind | Meaning | errno for the engine |
|---|---|---|
| `OutOfRange` | the range is outside the source | `EINVAL` |
| `Io` | the read failed; carries the OS error or the SCSI sense data | `EIO` |
| `Gone` | the file or the USB device is no longer there (unplugged) | `ENODEV` |
| `Timeout` | the device did not answer in time | `EIO` |
| `Refused` | the device or the system refused access (USB permission, SELinux) | `EACCES` |

- The errno mapping is in one function. The engine above sees only the errno; the app sees the kind
  and the message.
- **No panics.** No operation panics on any input or device answer.
- **Retries** are the source's own decision, bounded, and visible in its log. `Gone` is never
  retried.
- After `Gone`, every later call fails with `Gone`.

## Checks

- Host smoke test (goal 2): list a directory of a bcachefs image file through this trait.
- Android smoke test (goal 3): the same in an app on the tablet, from a file.
- The USB source's tests come with goal 5.

## Revision history

| Date | Decision | Summary |
|---|---|---|
| 2026-12-17 | none: the brief (review R22), see HANDOFF "For the owner" | Read-only: it rests on one constructor |
| 2026-12-15 | "the contracts, first version" | First version |
