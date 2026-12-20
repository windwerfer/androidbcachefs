# Test-images contract

> **Status:** draft · **Last updated:** 2026-12-20

## Images are files

1. **A test image is a file**, made with the engine's own tools (`bcachefs format` on a file), in a
   gitignored directory or under `/var/tmp/abfs/`. Never in the repository if it is larger than a
   few hundred KiB.
2. **Never on a real device without the owner.** No session formats, writes to or partitions a
   real disk, a USB stick, a phone's storage or any `/dev` node. This holds until the owner opens a
   named device for a named task, by an entry in [decisions.md](../agents/decisions.md); none is
   open today. Reading `/proc/partitions` or `lsblk` is fine; a write is not.
3. **No privileges.** Images are made without root, sudo, loop devices or a mount. Files get into
   an image at format time, by `bcachefs format --source=DIR` on the image file (upstream
   `src/commands/format.rs` and `src/copy_fs.rs` at 66f0d49), as `scripts/make-test-image.sh` does.
4. **An image is made by a script** in `scripts/`, from pinned tools, so that anyone can make it
   again. The script records what the image contains (names, sizes, a hash of each file), and that
   record is what a test compares against.
5. **Hostile images are welcome.** A truncated or corrupt image is a test case: the engine must give
   an error, never crash ([block-source](block-source.md)).

## Images on the tablet

- An image goes only into the test app's own files directory, streamed as that app:
  `adb shell -T "run-as PKG sh -c 'cat > files/IMAGE.tmp && mv files/IMAGE.tmp files/IMAGE'" < IMAGE`
  (`-T`: the shell protocol without a pty passes the bytes as they are and waits for the command),
  then checked by its sha256 through `run-as`. `scripts/android-smoke.sh` does this, and at the end
  uninstalls the app, which removes the image with it, unless `--keep`. The tablet's own storage
  is never formatted.
- The adb server runs on the owner's host, which the tablet is plugged into (set-up:
  [android-build](../android-build.md)). No emulator.

## Real USB disks (goal 5)

- The app only reads a USB disk ([block-source](block-source.md#read-only)). A disk for a test is
    one the owner made and named for it; sessions never make one.
- The owner's test stick (decision E12) and how the owner makes it: [usb-stick](../usb-stick.md).

## Revision history

| Date | Decision | Summary |
|---|---|---|
| 2026-12-20 | owner approved 2026-12-19 (plan-goal5) | Real USB disks: a pointer to usb-stick.md |
| 2026-12-16 | factual correction | Images on the tablet: the adb set-up is described in android-build.md, not here |
| 2026-12-16 | "tablet clean-up" | Images on the tablet: how the script sends them (`adb shell -T`, run-as) and removes them (uninstall unless `--keep`) |
| 2026-12-15 | none in decisions.md: rule 3 settled as it foresaw | Rule 3: files go in with `bcachefs format --source` |
| 2026-12-15 | "the contracts, first version" | First version |
