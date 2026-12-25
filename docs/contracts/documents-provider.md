# DocumentsProvider contract

> **Status:** draft · **Last updated:** 2026-12-25

Other apps see a bcachefs disk only through our `DocumentsProvider`, in the system file picker and
in any app that uses the Storage Access Framework. This contract fixes what they see. It comes into
use with the USB OTG MVP (roadmap goal 5).

## Roots

- One root per opened bcachefs filesystem. It appears when the user has granted USB permission and
  the filesystem has opened, and disappears when the disk is unplugged or closed; the provider
  notifies the roots URI each time. Another for its damaged files is there only on request (*The rescue place*).
- A root's title is the filesystem's label, or its UUID if it has none.
- A root's summary is the device's name. Before it stands what is known of the disk's damage, also if only the data of files is
  concerned: that it is damaged, or that not everything could be read. After a replug only that it is damaged is still known. After the name
  stands that it is locked.
- Root flags: `FLAG_LOCAL_ONLY | FLAG_SUPPORTS_IS_CHILD` (2 | 16 = 18), no other. Never
  `FLAG_SUPPORTS_CREATE`. Without `FLAG_SUPPORTS_IS_CHILD` the system picker hides the root from
  `ACTION_OPEN_DOCUMENT_TREE` (the request apps such as Total Commander make; owner, 2026-12-20).

## Documents

- A document id is stable: built from the root and the engine's own identity of the file (subvolume and inode), not from a list position,
  and the same after the disk is unplugged and plugged in again and after the app restarts, so an app may keep it as a saved location
  (owner, 2026-12-21).
- Columns: display name, MIME type (from the name's extension by a table in Rust, without regard to case, `application/octet-stream` if
  unknown; `Document.MIME_TYPE_DIR` for a directory), size, last modified (the file's mtime), flags.
- Document flags are never any of `FLAG_SUPPORTS_WRITE`, `FLAG_SUPPORTS_DELETE`, `FLAG_SUPPORTS_RENAME`, `FLAG_SUPPORTS_MOVE`,
  `FLAG_SUPPORTS_COPY`, `FLAG_SUPPORTS_REMOVE`, `FLAG_DIR_SUPPORTS_CREATE`.
- Regular files and directories are shown. A symlink is shown as what it points to only when its target is relative and resolves below the
  filesystem's root, through at most 40 symlinks; an absolute target (the mount point is unknown), one that leaves the root, a dangling
  one, a longer chain, or one that ends in anything but a regular file or a directory is left out. Device nodes, FIFOs and sockets are
  left out. That does not depend on which folder was listed first: a parent that is not known yet is read from the disk, and a symlink
  whose way cannot be told is an entry left out with a warning.
- A symlink to a directory is listed under the link's name with `MIME_TYPE_DIR` and the target directory's document id, so it opens as
  that directory: one directory under two names, as a regular file with hard links (owner, 2026-12-21, Q2 = a); the id's own row keeps the
  target's name. A symlink to a regular file keeps its own id and reads the target's bytes.

## Trees

- `isChildDocument(parent, document)` is true when `document` is `parent` itself (as Android's own `FileSystemProvider` answers;
  `DocumentsProvider` allows that case before it asks) or lies below it, directly or deeper. Android calls it for every request through a
  tree URI and refuses the request with `SecurityException` when it is false.
- It is answered from the directories each document was listed in since its volume opened (by a listing, a lookup, or a symlink's
  resolution), without reading the disk; a regular file with hard links is below each directory it was listed in. A symlink to a regular
  file is below the directory that holds the link, not its target's; a symlink to a directory is its target, below the target's
  directories only, so a tree rooted at the link's directory does not hold a target that lies elsewhere. The walk visits each directory
  once, so it ends on any input.
- The same id twice is true on any volume open and not gone, locked or not. Otherwise it is false, and never throws, for an id that is not
  ours, two ids of different volumes, a volume closed, gone or locked, a document not listed since the open, and a failure of the call
  (logged).

## The rescue place

- A second root, "Rescue: TITLE", behind the disk's own, only while the user has it on in our app. It can be on only for an open disk of
  which damage is known or not everything could be read. It goes when the disk is closed or unplugged and is never kept.
- Its root id is `UUID:zeroes`, its document ids `UUID:zeroes:NAMED:subvol:inum`: `zeroes` is how a file is rescued, NAMED (`folder`,
  `whole`, `unverified`, `incomplete`) as what the document was listed, which decides how it is read. No id of one place is found in, or a
  child in, the other. While the place is off its ids throw `FileNotFoundException`. The disk's own root refuses what it refused before.
- It lists every folder, and of the files only those known to be damaged, unread or unverified; with "all files" also the others. A warning
  above each folder says so. A listing leaves out what the normal one does.
- `NAME.incomplete`, of the type `application/octet-stream`: a damaged or unread file. What cannot be had is zeroes at its place, at the
  full size. `STEM.unverified.EXT`, of its own type: a file that cannot be verified, but in which no loss could go unnoticed; read as it is,
  an error where a checksum is wrong. A file with its own name: nothing is known to be wrong; a wrong checksum is an error. A name is cut
  before these words to stay within 255 bytes. Two files of a folder that would be called the same have their inode's number before the word
  (`NAME.4099.incomplete`).
- A file that could not be judged is `incomplete`, and the warning says so: no answer of the device, or 10 s of judging in this listing.
- Zeroes stand for data that is damaged or behind a bad sector, for what a lost or unreadable btree node would have told of, and for shared
  data that a writer marked as not found. A device that is gone or does not answer in time is an IO error.
- How much is missing of a file is in our app's list, not told to the reading app: "at least" so much if it was not read to its end, not
  all could be told, or that changed after the open. If nothing is known of it, that is said in place of a number.

## Read-only behaviour

- `openDocument` with mode `"r"` returns a read-only file descriptor that reads through the engine. Any other mode (`"w"`, `"wt"`, `"wa"`,
  `"rw"`, `"rwt"`) throws `UnsupportedOperationException`; it is never quietly downgraded to `"r"`.
- `createDocument`, `deleteDocument`, `renameDocument`, `moveDocument`, `copyDocument` and `removeDocument` throw
  `UnsupportedOperationException`.
- Nothing the provider does writes to the disk, its metadata or its journal.

## Failure

- `openDocument` of a file that cannot be trusted throws `FileNotFoundException`: no descriptor, no byte, but in the rescue place, whose
  names say what a file is. Its message starts with why: `Damaged` (something of the file is missing or wrong), `Unverified` (it looks
  whole, but metadata on the way to it failed its checksum and has no good copy) or `Unread` (that metadata could not be read; the disk may
  be sound). If the option below would open the file, or a loss in it could not be noticed, that of `Unverified` ends with the name of our
  app, as do those of a file that is `Damaged` or `Unread`: it has a warning about such files, over its screen, or behind a button on its
  first screen once the user has closed one. While the app is not on the screen a notification leads to that warning; it names no file. A wrong checksum in the file's data is found only by reading it, and fails that read. One
  exception in the disk's own root, off unless the user has allowed it: with the option "Open unverified files too" a file refused as
  `Unverified` opens under its own name, unless a loss in it could not be noticed; one that is `Damaged` or `Unread` never does. A file that
  is open keeps to the option as it was at its open: it has to be opened again. A read that fails is an error with it too.
- An entry that cannot be read, or whose row cannot be made, because of damage or a failed read is left out of its folder's listing, and
  logged; the other entries are listed, also those behind a part of the folder that cannot be read. The listing fails only if nothing of the
  folder can be read, or if the whole device fails.
- A listing carries a warning (`EXTRA_ERROR` in the cursor's extras) if entries of the folder were left out, and in every folder if the
  disk's metadata is damaged or could not be read whole. It says *damaged* only of damage, else that something could not be read. How many
  entries were left out it says only if each of them would be shown. Damage only in the data of files gives no warning in folders; a sound
  disk gives none anywhere; the rescue place has its own above each folder. No other app is told more while it copies a folder.
- When the disk is known to be worse than was told, the provider notifies the roots URI and, for the open folders, the URI set on each
  listing's cursor. Only then: a few times for each open of a disk, however many reads fail.
- A failed read gives the reading app an IO error on its descriptor; the provider does not crash.
- After the disk is unplugged, open descriptors fail every further read with an IO error, the root disappears, and queries on its documents
  throw `FileNotFoundException`. A descriptor opened before the unplug keeps failing after the same disk is plugged in again; `openDocument`
  of the same id then returns a new descriptor that reads.
- An encrypted filesystem whose key has not been given shows its root with no children until the user enters the key in our app; the
  provider never asks for a key itself.

## Checks

On the host, below JNI: `tools/app/rust/tests/image.rs` (run by `scripts/host-smoke.sh`) lists the smoke image's root (flags 18:
`FLAG_LOCAL_ONLY | FLAG_SUPPORTS_IS_CHILD`) and every document (flags 0, MIME, size, bytes; the symlink shown as its target), refuses mode
`"w"`, checks `isChildDocument`'s answer for every document against each directory above it, itself, its siblings and ids that are not ours,
and checks the unplugged and the locked (encrypted) root and closed roots' documents, and the image closed and opened again: a read through
a handle of the first open fails, the same id opens anew; on the links image (`make-test-image.sh --kind links`) each symlink to a directory
(direct, chained, to the root) by its target's id and children, and the broken, escaping, absolute and looping ones left out. Unit tests in
`registry.rs` cover hard links and a loop, in `resolve.rs` the symlink rules. `tools/app/rust/tests/damage.rs` checks on damaged images that
no file is opened that cannot be trusted, that a listing which is wrong has its warning and the summary its word, that a sound disk has
neither, and that a change is told once. `scripts/android-build.sh` checks that both APKs' manifests guard the provider with
`MANAGE_DOCUMENTS` and runs Android lint.

On the tablet, `scripts/usb-provider-smoke.sh` runs the debug build's self-check inside the app (owner decision 2026-12-20, option A): the
root's flags, every document walked and read against the expected manifest, every write mode refused, every document through the root's tree
URI, and one outside a subdirectory's tree refused with `SecurityException`. The image root (`--phase image`, decision E11) is the automatic
run; the USB stick (`--phase both`) needs the owner (E12). `--phase replug`, also with the owner's stick, checks *Failure* across a replug
in one app process: a descriptor held open fails with `EIO` after the unplug and again after the replug, the same document id then opens
anew and its bytes match the manifest. What has run is in [works](../works.md).

## Revision history

| Date | Decision | Summary |
|---|---|---|
| 2026-12-25 | a notification leads to the warning (owner, 2026-12-24; plan-damage D9) | *Failure*: a refused file |
| 2026-12-25 | rescue on request, `NAME.incomplete` (owner, 2026-12-23, R4 and R6; plan-damage D8) | *The rescue place* (new); *Roots*, *Failure*: what it changes there |
| 2026-12-25 | a damaged folder opens (owner, 2026-12-22; plan-damage D5 and section 7) | *Roots*: the summary; *Failure*: a folder listed in part, the warning on a listing, when a change is told; *Checks*: the damage test |
| 2026-12-25 | "the user need not search for it" (owner, 2026-12-24; plan-goal6 S6) | *Failure*: when the message for `Unverified` names our app, and where that tells of it; a file open from before the option |
| 2026-12-24 | "unverified files open only when the user has allowed it" (owner, 2026-12-24; plan-damage D12) | *Failure*: the exception for `Unverified` |
| 2026-12-23 | a damaged folder opens (owner, 2026-12-22; review of plan-damage D2) | *Failure*: a bad entry does not fail its folder's listing |
| 2026-12-23 | the strict rule for damaged disks (owner, 2026-12-23; plan-damage D2) | *Failure*: a file that cannot be trusted does not open; *Checks*: the damage test |
| 2026-12-22 | factual correction | *Checks*: the script has a replug phase |
| 2026-12-21 | factual correction (review-goal5 26) | *Checks*: the image test lists the root with flags 18, as *Roots* says |
| 2026-12-21 | "a symlink to a directory opens as its target" (owner, 2026-12-21, Q2 = a) | *Documents*: a symlink to a directory carries its target's id; *Trees*: below the target's directories; *Checks*: the links image |
| 2026-12-21 | "document handles bound to the volume's open" (owner, 2026-12-21, Q1 = b) | *Documents*: ids stable across replug and app restart; *Failure*: descriptors of an earlier open fail after replug, a new open works; *Checks*: the reopen test |
| 2026-12-20 | "FLAG_SUPPORTS_IS_CHILD and isChildDocument" (owner, 2026-12-20) | Root flags 18; *Trees* (new): what `isChildDocument` answers and how; *Checks*: the host test's tree checks and the tablet self-check |
| 2026-12-20 | E7 (owner, 2026-12-19); factual correction | Symlinks: "inside the same filesystem" made exact (relative, below the root, at most 40 links); MIME by a table in Rust; *Checks*: the host test and the build's checks, the tablet runs still to come |
| 2026-12-15 | "the contracts, first version" | First version |
