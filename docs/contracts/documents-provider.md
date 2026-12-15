# DocumentsProvider contract

> **Status:** draft · **Last updated:** 2026-12-15

Other apps see a bcachefs disk only through our `DocumentsProvider`, in the system file picker and
in any app that uses the Storage Access Framework. This contract fixes what they see. It comes into
use with the USB OTG MVP (roadmap goal 5).

## Roots

- One root per opened bcachefs filesystem. It appears when the user has granted USB permission and
  the filesystem has opened, and disappears when the disk is unplugged or closed; the provider
  notifies the roots URI each time.
- A root's title is the filesystem's label, or its UUID if it has none.
- Root flags: `FLAG_LOCAL_ONLY`, and `FLAG_SUPPORTS_IS_CHILD` if it is implemented. Never
  `FLAG_SUPPORTS_CREATE`.

## Documents

- A document id is stable while the filesystem is open: built from the root and the engine's own
  identity of the file (subvolume and inode), not from a list position.
- Columns: display name, MIME type (from the name's extension, `application/octet-stream` if
  unknown; `Document.MIME_TYPE_DIR` for a directory), size, last modified (the file's mtime), flags.
- Document flags are never any of `FLAG_SUPPORTS_WRITE`, `FLAG_SUPPORTS_DELETE`,
  `FLAG_SUPPORTS_RENAME`, `FLAG_SUPPORTS_MOVE`, `FLAG_SUPPORTS_COPY`, `FLAG_SUPPORTS_REMOVE`,
  `FLAG_DIR_SUPPORTS_CREATE`.
- Regular files and directories are shown. A symlink is shown as what it points to only when the
  target is inside the same filesystem; otherwise it is left out. Device nodes, FIFOs and sockets
  are left out.

## Read-only behaviour

- `openDocument` with mode `"r"` returns a read-only file descriptor that reads through the engine.
  Any other mode (`"w"`, `"wt"`, `"wa"`, `"rw"`, `"rwt"`) throws `UnsupportedOperationException`;
  it is never quietly downgraded to `"r"`.
- `createDocument`, `deleteDocument`, `renameDocument`, `moveDocument`, `copyDocument` and
  `removeDocument` throw `UnsupportedOperationException`.
- Nothing the provider does writes to the disk, its metadata or its journal.

## Failure

- A failed read gives the reading app an IO error on its descriptor; the provider does not crash.
- After the disk is unplugged, open descriptors fail every further read with an IO error, the root
  disappears, and queries on its documents throw `FileNotFoundException`.
- An encrypted filesystem whose key has not been given shows its root with no children until the
  user enters the key in our app; the provider never asks for a key itself.

## Checks

None yet: the provider comes with goal 5. Its first test lists a root and checks the flags above.

## Revision history

| Date | Decision | Summary |
|---|---|---|
| 2026-12-15 | "the contracts, first version" | First version |
