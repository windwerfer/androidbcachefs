# JNI-boundary contract

> **Status:** draft · **Last updated:** 2026-12-25

Rust holds the engine, the block sources and mass storage, and the app's logic and screens (egui); minimal Java glue holds only what
Android requires (the Activity, the view and its touches, USB permission, the DocumentsProvider's entry points, the notifications and their service). There is no Kotlin
(owner decision 2026-12-17). They meet at one boundary of hand-written JNI calls over jni-sys (decision E2, 2026-12-19: uniffi's Android
bindings are Kotlin with JNA). Each call is one Java `static native` method, one call into Rust and back.

## What crosses

From Java to Rust:

| What | How |
|---|---|
| Where the app keeps its settings | the app's files directory, a path, once; Rust reads and writes one small text file in it |
| The smoke test (goal 3) | the app's files directory, a path; Rust opens `smoke.img` in it read-only |
| An image file to open, **debug builds only** (decision E11) | the app's files directory and a plain file name in it; Rust opens that file read-only |
| A USB device to open (goal 5) | the file descriptor of a `UsbDeviceConnection` and the device's name, nothing else: Rust reads the descriptors and finds the interface and endpoints |
| A key for an encrypted filesystem | the key bytes; the engine never asks the keyring ([decisions](../agents/decisions.md), 2026-12-15) |
| A request on an open filesystem | a root id or a document id (two for `isChild`), the projection (column names); for reads a document handle, an offset, a length and the buffer; for `release` a handle |
| A USB device not opened | its name, and whether the user had allowed it |
| The screen (goal 6) | whether the app's activity is on it; that there is a new OpenGL context; the surface's size, density, font scale, night mode and insets; touches; Back. Numbers and booleans, all checked in Rust |

From Rust to Java:

| What | How |
|---|---|
| The smoke test's outcome | the text for the screen; the result itself is in a file Rust wrote |
| An open filesystem | its root id (the filesystem's UUID); Java never sees a pointer |
| Roots, a document, a directory listing | a `MatrixCursor` Rust builds in the projection Java passed: name, MIME type, size, time, flags, a stable id; for a listing also a warning, a text in its extras |
| An open document | a handle (a `long`) and its size; Java never sees a pointer |
| File data | bytes copied into a buffer Java owns |
| Whether a document is below another; that a disk is known to be worse than was told, or its rescue place changed | a boolean |
| When the screen is drawn next | a `long`: 0 at once, above 0 ask again in so many milliseconds, below 0 never: show the text instead |
| What the user pressed that needs Android | texts: the kind, what to tell the user if no app takes it, and what it is about (`files`: a root id, for the file browser; `share`: the report); also the one question for a permission (`permission`: its name) |
| A notification | texts: which of the two (`disks`, `refused`), its channel's name, title, text, and for each button its name and a root id; the first alone: it goes. Never the name of a file |
| An error | see *Errors* |

Nothing else crosses: no raw pointers, no callbacks into Java from engine threads, no shared mutable state. A new kind of call changes this contract.

## The calls

| Java (`org.androidbcachefs.`) | What | Throws |
|---|---|---|
| `UsbVolumes.filesDir(path)` | right after the library is loaded, before any call that could open a file: the kept settings are read | nothing: logged, the settings are the defaults |
| `UsbVolumes.open(fd, device)` | open the USB disk, register its filesystem; its root id | `IOException` |
| `UsbVolumes.close(rootId)` | close it, remove its root | `IOException` |
| `UsbVolumes.notOpened(device, allowed)` | why a plugged-in device is not open | nothing |
| `UsbVolumes.worse()` | waits until a disk is known to be worse than was told, or its rescue place comes, goes or shows other files; then Java notifies the roots and the open folders. False: it cannot wait | nothing: logged |
| `DiskService.notice()` | waits until a notification is to be shown, changed or removed; Java does that before it asks again. Null: it cannot wait | nothing: logged |
| `DiskService.front(inFront)` | whether the activity is on the screen: then a refused file has no notification, and that of the disks is given again | nothing: logged |
| `DiskService.answered()` | the user answered the question for notifications: it does not come again | nothing: logged |
| `MainActivity.status()` | the plain text: shown if the screens cannot be drawn, and the view's description | nothing |
| `UiView.created()`, `resumed()`, `window(...)`, `touch(action, pointer, x, y)` | a new OpenGL context; the app is on the screen again; what Android says of the window; one touch | nothing |
| `UiView.goBack()` | Back; false: leave the app | nothing |
| `UiView.draw(width, height)`, `due()` | one frame; whether one is due. Both answer when to draw next | nothing |
| `UiView.action()` | what waits for Java, once, or null | nothing |
| `Provider.roots(projection)` | a row per open filesystem | `FileNotFoundException` |
| `Provider.document(id, projection)`, `Provider.children(id, projection)` | a document's row; a directory's shown entries | `FileNotFoundException` |
| `Provider.open(id, mode)` | open a regular file for a proxy descriptor: `long[]` `{handle, size}` | `UnsupportedOperationException` for any mode but `"r"`, else `FileNotFoundException` |
| `Provider.read(handle, offset, size, data)` | up to `size` bytes of the open document into `data`; the count | `ErrnoException(EIO)` |
| `Provider.release(handle)` | free the handle (`ProxyRead.onRelease`) | nothing: a handle not open is logged |
| `Provider.isChild(parentId, id)` | for `isChildDocument`: whether `id` is `parentId` or below it ([documents-provider](documents-provider.md), *Trees*) | nothing: false on any failure, logged (Android then refuses the tree request itself) |
| `DebugImageActivity.openImage(filesDir, name)`, **debug builds only** | open the image file, register its filesystem; text: its root id or the error. Then writes the full report to `report.txt` in `filesDir`, the app's own folder, also if the name is refused | nothing: errors are text |
| `SmokeActivity.runSmoke`, `runUsbSmoke`, `usbNotOpened` (the smoke app) | the smoke test, its USB mode, why no stick opened; text | nothing: errors are text |

**Debug-only** (owner decision 2026-12-20, for E11's image root): `openImage` exists only in the
debug APK. Its Java class is in the debug source set and its Rust export behind the cargo feature
`debug-image`, which only the debug APK's library is built with; the release APK has neither, and
`scripts/android-build.sh` fails if the release library exports it or the release APK holds the
class. No release build may open an image file through the boundary.

## Ownership

- **File descriptors:** Java owns what it opened. Rust `dup()`s an fd it keeps after the call returns and closes only its duplicate. A
  function that takes ownership says so in its name.
- **Roots:** closing a root releases the source; any later call on it or its documents fails with an error, never with undefined behaviour.
- **Document handles:** `Provider.open` makes a handle bound to the current open of the document's volume; Java owns it and frees it once
  with `Provider.release` (from `ProxyRead.onRelease`, or when no descriptor could be made). Once that volume closes (unplug), every read of
  its handles fails for good, also after the same filesystem is opened again; `Provider.open` of the same document id then makes a new
  handle. A handle never given or already released is refused with an error, never a panic. Handles are never reused in a process.
- **Keys:** Rust wipes its copy after use. Java keeps a key only as long as the user asked.

## Threading

- Every call into Rust is blocking and may take as long as the disk does. Java never makes one on the main thread ([code-quality](code-quality.md) rule 9), but for `DiskService.front`, which waits for nothing.
- **The calls of `UiView`** run on its render thread and wait for no engine call: a frame shows a copy of what the app last knew.
- Rust may run threads of its own (the engine does); they never call into Java. `UsbVolumes.worse` and `DiskService.notice` each wait on a Java thread of their own instead.
- **All engine work runs on one native thread that never exits.** The engine's set-up registers its thread with RCU for the life of the
  process, and a registered thread that exits crashes the process later ([gaps](../gaps.md) G18). A call from Java hands its work to that
  thread and waits for the answer; no engine call runs on a Java thread.
- A root may be used from several Java threads; Rust serializes what needs it.

## Errors

- Every call that can fail returns an error, not a sentinel value. In Java it is the exception Android expects at that entry (*The calls*),
  thrown by Rust, its message starting with the error's kind (the smoke app's calls return their error as text; `isChild` returns false and
  logs the error, as `isChildDocument` declares no exception and false is the safe answer); the kinds are those of
  [block-source](block-source.md#error-model) plus `NotFound`, `NotADirectory`, `KeyNeeded`, `Unsupported` (an on-disk feature, a device or
  a request this version does not read), `Damaged`, `Unverified` and `Unread` (a file refused at its open or at a later read,
  [documents-provider](documents-provider.md#failure)) and `Internal`.
- **No panics across the boundary.** Rust code reachable from the boundary does not panic on any input; a panic is a bug. The app's library
  is built with `panic = "unwind"` (upstream's release profile sets `panic = "abort"`, `bcachefs-tools/Cargo.toml` at 66f0d49; it does not
  apply to our own workspace). The boundary catches a panic (`catch_unwind`, `tools/android-glue`), on the calling thread and on the engine
  thread, and turns it into `Internal`.
- **The first caught panic poisons the engine.** That call and every later call return an error whose message names the poisoning, without
  running the engine again; only a new process clears it.
- **A panic while drawing does not poison the engine**, whose state it does not use: the app shows its plain text from then on.
- No error is swallowed on either side; an `Internal` error is logged with its message.

## Read-only

The boundary has no call that writes, creates, renames or deletes anything on the disk.

## Checks

The Android smoke test (roadmap goal 3), `scripts/android-smoke.sh`: the app passes its files directory through the boundary
(`tools/android-smoke`), Rust opens the image read-only and hands the engine its descriptor, and the manifest of every directory and file
read must match the host's. It checks the threading rule (the app must still be alive after its result), not the error kinds or the
poisoning (G11).

On the host: `tools/android-glue/tests/poison.rs` forces a panic on the engine thread and on the calling thread (the poisoning);
`tools/app/rust/tests/image.rs` (run by `scripts/host-smoke.sh`) checks the app's calls below JNI, their rows and error kinds, and handles
across a close and a reopen of the same filesystem; `scripts/android-build.sh` checks that the app's library exports every call (the
debug-only one in the debug library only). The tests in `tools/app/rust/src/view/` check the screen's calls below JNI, without OpenGL. The
JNI layer itself runs only on Android: `scripts/usb-provider-smoke.sh` runs it on the tablet ([works](../works.md#provider-smoke-test)).

## Revision history

| Date | Decision | Summary |
|---|---|---|
| 2026-12-25 | a notification for the connected stick and its service (owner, 2026-12-22, Q6), and one that leads to the warning (owner, 2026-12-24; plan-damage D9) | *What crosses*, *The calls*, *Threading*: `DiskService.notice`, `front`, the one call on the main thread, `answered`; the question for a permission |
| 2026-12-25 | rescue on request (owner, 2026-12-23, R4 and R6; plan-damage D8) | *What crosses*, *The calls*: `UsbVolumes.worse` also tells of the rescue place; no new call |
| 2026-12-25 | a damaged folder opens (owner, 2026-12-22; plan-damage D5 and section 7) | *What crosses*: a listing's warning; *The calls*, *Threading*: `UsbVolumes.worse` |
| 2026-12-25 | "the Java-Rust contract and the Java grow as in the plan's section 3" (owner, 2026-12-22, Q2 = a) | *What crosses*: what a press gives to Java, for the file browser and the share sheet; *The calls*: `UsbVolumes.filesDir` |
| 2026-12-25 | "the Java-Rust contract and the Java grow as in the plan's section 3; a crash of only the drawing code does not stop other apps from reading" (owner, 2026-12-22, Q2 = a) | the screen: *What crosses*, *The calls* (`UiView`, `UsbVolumes.notOpened`), *Threading*, *Errors*, *Checks* |
| 2026-12-24 | "tests must be able to fetch the log without the owner, from logcat or from a file in the app's own folder" (owner, 2026-12-22, Q4) | *The calls*: `DebugImageActivity.openImage`, debug builds only, also writes `report.txt`; no new call, nothing on the disk |
| 2026-12-24 | factual correction | *Errors*: a read can fail as `Damaged`, `Unverified` or `Unread` too |
| 2026-12-23 | the strict rule for damaged disks (owner, 2026-12-23; plan-damage D2) | *Errors*: the kinds `Damaged`, `Unverified`, `Unread` |
| 2026-12-22 | factual correction | *Checks*: the JNI layer has run on the tablet |
| 2026-12-21 | "document handles bound to the volume's open" (owner, 2026-12-21, Q1 = b) | *What crosses*: a document handle; *The calls*: `Provider.open` returns `{handle, size}`, `Provider.read` takes the handle, `Provider.release` (new); *Ownership*: document handles; *Checks*: the reopen test |
| 2026-12-20 | "FLAG_SUPPORTS_IS_CHILD and isChildDocument" (owner, 2026-12-20) | *What crosses* and *The calls*: `Provider.isChild`, a boolean, throws nothing |
| 2026-12-20 | "a debug-only JNI call for E11's image root" (owner, 2026-12-20) | *What crosses* and *The calls*: `DebugImageActivity.openImage`, debug builds only; *Debug-only* (new): how it is kept out of release builds; *Checks*: the APKs are built, the release one checked for the call |
| 2026-12-20 | E2 (owner, 2026-12-19) | Hand-written JNI over jni-sys, not uniffi; Java passes the USB fd only, Rust finds the interface and endpoints; *The calls* (new); Rust throws the exception Android expects at each entry, the kind in its message; roots and documents by id instead of handles; *Checks*: the host tests |
| 2026-12-19 | "drop Kotlin" (owner, 2026-12-17) | Java glue instead of Kotlin; the smoke test's call passes the files directory and returns text |
| 2026-12-16 | factual correction | *Checks*: the Android smoke test exists and is the check |
| 2026-12-16 | "panic policy: catch, then poison" | Errors: a caught panic poisons the engine; Threading: one engine thread that never exits (G18) |
| 2026-12-15 | "the contracts, first version" | First version |
