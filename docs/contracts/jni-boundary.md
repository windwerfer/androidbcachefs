# JNI-boundary contract

> **Status:** draft · **Last updated:** 2026-12-15

Rust holds the engine, the block sources and mass storage; Kotlin holds the thin Android layer
(USB permission, the DocumentsProvider, the UI). They meet at one boundary, generated with uniffi
where it can express the call; hand-written JNI only where it cannot, with the reason recorded.

## What crosses

From Kotlin to Rust:

| What | How |
|---|---|
| An image file to open (smoke test 3) | a file descriptor Kotlin opened read-only |
| A USB device to open (goal 5) | the file descriptor of a `UsbDeviceConnection` and the interface and endpoint numbers Kotlin found |
| A key for an encrypted filesystem | the key bytes; the engine never asks the keyring ([decisions](../agents/decisions.md), 2026-12-15) |
| A request on an open filesystem | a path or a document id, and for reads an offset and a length |

From Rust to Kotlin:

| What | How |
|---|---|
| An open filesystem | an opaque handle object; Kotlin never sees a pointer |
| A directory listing, a stat | plain records: name, kind, size, times, a stable id |
| File data | bytes copied into a buffer Kotlin owns |
| An error | see *Errors* |

Nothing else crosses: no raw pointers, no callbacks into Kotlin from engine threads, no shared
mutable state. Adding a kind of call is a change to this contract.

## Ownership

- **File descriptors:** Kotlin owns what it opened. Rust `dup()`s an fd it keeps after the call
  returns and closes only its duplicate. A function that takes ownership says so in its name.
- **Handles:** closing a handle (or dropping it) releases the source; any later call on it fails
  with an error, never with undefined behaviour.
- **Keys:** Rust wipes its copy after use. Kotlin keeps a key only as long as the user asked.

## Threading

- Every call into Rust is blocking and may take as long as the disk does. Kotlin never makes one on
  the main thread ([code-quality](code-quality.md) rule 9).
- Rust may run threads of its own (the engine does); they never call into Kotlin.
- A handle may be used from several Kotlin threads; Rust serializes what needs it.

## Errors

- Every call that can fail returns an error, not a sentinel value. In Kotlin it is an exception of
  one sealed type carrying a kind and a message; the kinds are those of
  [block-source](block-source.md#error-model) plus `NotFound`, `NotADirectory`, `KeyNeeded`,
  `Unsupported` (an on-disk feature the engine does not read) and `Internal`.
- **No panics across the boundary.** Rust code reachable from the boundary does not panic on any
  input; a panic is a bug. Where panics unwind, the boundary catches one (uniffi does this;
  hand-written JNI uses `catch_unwind`) and turns it into `Internal`. Upstream's release profile
  sets `panic = "abort"` (`bcachefs-tools/Cargo.toml` at 11c35f7), which makes catching a no-op and
  ends the app process instead; which profile the app's library uses is open ([gaps](../gaps.md)
  G11).
- No error is swallowed on either side; an `Internal` error is logged with its message.

## Read-only

The boundary has no call that writes, creates, renames or deletes anything on the disk.

## Checks

None yet: the Android layer does not exist. The first check comes with the Android smoke test
(roadmap goal 3): open an image file through the boundary and list a directory.

## Revision history

| Date | Decision | Summary |
|---|---|---|
| 2026-12-15 | "the contracts, first version" | First version |
