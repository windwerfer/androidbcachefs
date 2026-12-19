# JNI-boundary contract

> **Status:** draft · **Last updated:** 2026-12-19

Rust holds the engine, the block sources and mass storage, and the app's logic (with egui for the
real UI, later); minimal Java glue holds only what Android requires (the Activity, USB permission,
the DocumentsProvider's entry points). There is no Kotlin (owner decision 2026-12-17). They meet
at one boundary, generated with uniffi where it can express the call; hand-written JNI only where
it cannot, with the reason recorded.

## What crosses

From Java to Rust:

| What | How |
|---|---|
| The smoke test (goal 3) | the app's files directory, a path; Rust opens `smoke.img` in it read-only |
| A USB device to open (goal 5) | the file descriptor of a `UsbDeviceConnection` and the interface and endpoint numbers Java found |
| A key for an encrypted filesystem | the key bytes; the engine never asks the keyring ([decisions](../agents/decisions.md), 2026-12-15) |
| A request on an open filesystem | a path or a document id, and for reads an offset and a length |

From Rust to Java:

| What | How |
|---|---|
| The smoke test's outcome | the text for the screen; the result itself is in a file Rust wrote |
| An open filesystem | an opaque handle object; Java never sees a pointer |
| A directory listing, a stat | plain records: name, kind, size, times, a stable id |
| File data | bytes copied into a buffer Java owns |
| An error | see *Errors* |

Nothing else crosses: no raw pointers, no callbacks into Java from engine threads, no shared
mutable state. Adding a kind of call is a change to this contract.

## Ownership

- **File descriptors:** Java owns what it opened. Rust `dup()`s an fd it keeps after the call
  returns and closes only its duplicate. A function that takes ownership says so in its name.
- **Handles:** closing a handle (or dropping it) releases the source; any later call on it fails
  with an error, never with undefined behaviour.
- **Keys:** Rust wipes its copy after use. Java keeps a key only as long as the user asked.

## Threading

- Every call into Rust is blocking and may take as long as the disk does. Java never makes one on
  the main thread ([code-quality](code-quality.md) rule 9).
- Rust may run threads of its own (the engine does); they never call into Java.
- **All engine work runs on one native thread that never exits.** The engine's set-up registers
  its thread with RCU for the life of the process, and a registered thread that exits crashes
  the process later ([gaps](../gaps.md) G18). A call from Java hands its work to that thread and
  waits for the answer; no engine call runs on a Java thread.
- A handle may be used from several Java threads; Rust serializes what needs it.

## Errors

- Every call that can fail returns an error, not a sentinel value. In Java it is an exception of
  one type carrying a kind and a message (the smoke test's one call returns its error as text); the kinds are those of
  [block-source](block-source.md#error-model) plus `NotFound`, `NotADirectory`, `KeyNeeded`,
  `Unsupported` (an on-disk feature the engine does not read) and `Internal`.
- **No panics across the boundary.** Rust code reachable from the boundary does not panic on any
  input; a panic is a bug. The app's library is built with `panic = "unwind"` (upstream's release
  profile sets `panic = "abort"`, `bcachefs-tools/Cargo.toml` at 66f0d49; it does not apply to our
  own workspace). The boundary catches a panic (uniffi does this; hand-written JNI uses
  `catch_unwind`), on the calling thread and on the engine thread, and turns it into `Internal`.
- **The first caught panic poisons the engine.** That call and every later call return an error
  whose message names the poisoning, without running the engine again; only a new process clears
  it.
- No error is swallowed on either side; an `Internal` error is logged with its message.

## Read-only

The boundary has no call that writes, creates, renames or deletes anything on the disk.

## Checks

The Android smoke test (roadmap goal 3), `scripts/android-smoke.sh`: the app passes its files
directory through the boundary (`tools/android-smoke`, one hand-written JNI call), Rust opens the
image read-only and hands the engine its descriptor, and the manifest of every directory and file
read must match the host's. It checks the threading rule
(the app must still be alive after its result), not the error kinds or the poisoning (G11, G15).

## Revision history

| Date | Decision | Summary |
|---|---|---|
| 2026-12-19 | "drop Kotlin" (owner, 2026-12-17) | Java glue instead of Kotlin; the smoke test's call passes the files directory and returns text |
| 2026-12-16 | factual correction | *Checks*: the Android smoke test exists and is the check |
| 2026-12-16 | "panic policy: catch, then poison" | Errors: a caught panic poisons the engine; Threading: one engine thread that never exits (G18) |
| 2026-12-15 | "the contracts, first version" | First version |
