# Probe: a USB stick read by an app on a real tablet (gaps G24, G30)

Question: can a normal app read a whole-disk bcachefs USB stick through the engine using its own usbfs ioctls on the fd
of a `UsbDeviceConnection`? What happens when the stick is pulled mid-read, and what does Android itself do with the
stick? **Yes, it reads the whole stick and the result matches the manifest. A pull gives `EPROTO`, the walk ends in a
clean error and the app keeps running. Vold lists the disk but makes no volume for it, and the owner saw no setup or
format notification.**

- Device: Lenovo TB336FU, Android 16 (API 36), arm64-v8a, adb over Wi-Fi (`192.168.201.174:5555`). The script logs
  only the model, Android version and ABI. The kernel and build were not recorded on this run (for the ones recorded
  on 2026-12-15 see [works](../works.md#android-smoke-test))
- Stick: the owner's test stick (decision E12, made as [usb-stick.md](../usb-stick.md) says): INQUIRY "Generic
  Flash Disk 8.07", 122880000 blocks of 512 bytes, LUN 0 of 1, bulk IN 0x82, OUT 0x01, whole-disk bcachefs
- Date: 2026-12-20, walk 09:36:34Z (10:36 CET), unplug 09:38:04Z (10:38 CET)
- Code: the tree at c1a9271, which includes the 16 KiB usbfs fix (07ac701). The app (`org.androidbcachefs.smoke`,
  debug) was installed by the owner over USB, last updated 2026-12-20 10:29:17 (`--no-install`)

## Commands
```
scripts/usb-smoke.sh --no-install --phase walk      # log /var/tmp/abfs/logs/usb-smoke-walk.log
scripts/usb-smoke.sh --no-install --phase unplug    # log /var/tmp/abfs/logs/usb-smoke-unplug.log
```
Both runs had no terminal, so the script took the stick as already plugged in and did not ask the owner to replug it.
The owner tapped "Allow" in the USB permission dialog. In the unplug phase the app repeats the walk up to 1000 times,
and the owner pulled the stick when the script asked. The script then checks that the app has the same pid 10 s after
its result and that the crash buffer has nothing for it. Both runs printed `passed`.

## Results

### Walk (G24)
```
usb:/dev/bus/usb/001/002: USB interface 0 claimed, bulk IN 0x82, OUT 0x01
usb:/dev/bus/usb/001/002: open in 62 ms
usb:/dev/bus/usb/001/002: Generic Flash Disk 8.07, 122880000 blocks of 512 bytes, LUN 0 of 1
  with options: nochanges,read_only
recovering from clean shutdown, journal seq 106
usb:/dev/bus/usb/001/002: walk 1 of 1: 15 entries, 140517594 bytes of file data in 8.108 s
usb-smoke: ok: 15 entries read through the engine match /var/tmp/abfs/images/usb-stick/usb-stick.manifest
```
The app's own ioctls did everything here: they read the descriptors, unbound the kernel driver and claimed interface 0.
Neither seccomp nor SELinux refused any of them. All 15 entries match the stick's manifest (type, size, sha256, symlink
target), including `large-128m.bin` (134221825 bytes) and `grüße-日本.txt`. File data came in at 17.3 MB/s (140517594
bytes in 8.108 s). That figure is computed from the log and was not measured separately.

### Unplug (G24)
```
usb:/dev/bus/usb/001/002: open in 4 ms
usb:/dev/bus/usb/001/002: walk 1 of 1000: 15 entries, 140517594 bytes of file data in 8.021 s
usb:/dev/bus/usb/001/002: walk 2 of 1000: 15 entries, 140517594 bytes of file data in 7.816 s
usb:/dev/bus/usb/001/002: walk 3 of 1000: 15 entries, 140517594 bytes of file data in 7.697 s
usb:/dev/bus/usb/001/002: READ(10): data: EPROTO; reset recovery
usb:/dev/bus/usb/001/002: reset recovery failed: EPROTO: read error: EPROTO; every later read fails
btree node read error at btree inodes level 0/1 ... BLK_STS_IOERR at btree/read.rs:211
data read error ... error data_read_io_err at data/ptrs/read.rs:363            (5 times)
result.error: engine: walk 4 of 1000, failed after 6.289 s: reading large-128m.bin: data_read_io_err at data/ptrs/read.rs:363
releasing USB interface 0: No such device (os error 19)
usb-smoke: G24: result.error 29 s after the prompt: ...
usb-smoke: ok: a walk ended in a clean error
```
- Errno: the bulk transfer of a READ(10) in flight when the stick was pulled got `EPROTO`, not `ENODEV`. The BOT reset
  recovery then failed with `EPROTO` too, and the source stayed failed, as plan-goal5 2.4 intends. Only the interface
  release at the end got `ENODEV` (os error 19).
- The engine turned it into `BLK_STS_IOERR`, then `data_read_io_err`, and the walk ended with `result.error`.
  It printed "flagging btree inodes lost data" and scheduled recovery passes, but the filesystem was opened with
  `nochanges,read_only`, and the transport sends only the read allow-list.
- Timing: walk 4 failed 6.289 s after it started. The result came 29 s after the script's prompt, and that includes
  the owner's reaction time. The time from the pull itself to the error was not measured.
- The app survived: same pid 10 s after its result, nothing in the crash buffer.
- The open took 4 ms here and 62 ms in the walk phase. Why the two differ was not measured.

### What Android did with the stick (G30)
Walk phase, before the app opened the stick (the system log since 10:36:36 had no line from vold,
StorageManagerService, UsbHostManager, UsbDeviceManager or MediaProvider):
```
sm list-disks: disk:8,48 disk:179,0
sm list-volumes all:
  volume: private mounted null
  volume: public:179,1 mounted FFF3-D806
  volume: emulated;0 mounted null
```
Unplug phase, after the pull (system log since 10:38:08):
```
D/UsbHostManager( 1539): Removed device at /dev/bus/usb/001/002: Mass Storage
D/UsbHostManager( 1539): Removed device at /dev/bus/usb/002/001 was already gone
D/UsbHostManager( 1539): Removed device at /dev/bus/usb/001/001 was already gone
sm list-disks: disk:179,0
```
Vold saw the stick as disk `8,48` but made no volume for it. Only the SD card's `public:179,1` is listed. The disk was
gone after the pull. The owner observed (Thomas, 2026-12-20) that Android showed no setup or format notification when
the stick was plugged in.

## What it means
The read path of plan-goal5 works on real hardware inside an app, with no root: usbfs ioctls on the connection's fd,
BOT/SCSI, `Aligned`, the engine. The 16 KiB bulk piece size (07ac701) is enough. An unplug comes as `EPROTO` while a
transfer is in flight, and as `ENODEV` afterwards. Both lead to a clean, sticky error, and the app keeps running. S9
can rely on that for "the root gone after unplug". Android leaves a bcachefs stick alone, so G30's risk did not show up
on this tablet.

## Limits
- One tablet, one Android version, one stick, one pull. Another stick, kernel or pull moment may give another errno.
  The pull came during a data read of `large-128m.bin`, not a btree read or the open.
- The plug-in moment itself was not logged: both runs started with the stick already in. The G30 notification fact is
  the owner's observation, not a log line.
- The time from the pull to the error, and the read speed against usb-storage's 240-sector limit, were not measured.
  Only the four walk times above were.
- The kernel driver the app unbinds (`USBDEVFS_DISCONNECT`) is never bound again: not when the claim then fails, not
  when the app releases the interface. The stick has no kernel driver until it is plugged in again (no
  `USBDEVFS_CONNECT`: choices.md, g5-s4-usbfs; review-goal5 finding 22). For a read-only app that is harmless, and it
  keeps the disk from the system (G30). What the system does with a stick left without a driver was not looked at.
- Done through the smoke app, not the DocumentsProvider app (`tools/app`). That one has not run on the tablet (S9).
