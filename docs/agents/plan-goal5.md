# Plan goal 5: the USB OTG read-only MVP

> **Status:** plan; S1-S4 built, S5 done (tablet walk and unplug passed 2026-12-20, [probes/usb.md](../probes/usb.md)), S6-S8 built (E1-E13 answered, decisions 2026-12-19; S8's debug-only image call, owner decision 2026-12-20) · **Written:** 2026-12-19 (session goal5-plan) ·
> **Pin:** `66f0d49` · **Gaps:** G10 (USB part), G15, G16, G21, new G23-G32 ([gaps](../gaps.md)) ·
> **Contracts:** [block-source](../contracts/block-source.md),
> [jni-boundary](../contracts/jni-boundary.md),
> [documents-provider](../contracts/documents-provider.md),
> [code-quality](../contracts/code-quality.md), [test-images](../contracts/test-images.md)

Goal ([ROADMAP](../../ROADMAP.md) 5): a normal app (no root, no emulator) reads a bcachefs USB OTG
disk through the Android USB host API, SCSI over USB bulk in Rust behind `BlockSource`, and shows
it read-only to other apps through a DocumentsProvider. Owner rules that frame it: Rust, egui for
real UI later, no Kotlin, minimal Java (USB permission, DocumentsProvider entry points); a caught
panic poisons the engine; nothing upstream without the owner. No engine patch is planned: the
series 0006-0009 already takes any `BlockSource` (plan-g10, section 4). Facts below that nobody
has measured are marked "not measured"; section 3 says which run measures each.

Decisions the owner is asked for are in section 6 (E1-E13). Sessions are in section 5; the first
one can start once E1-E4 are answered.

## 1. Architecture

### 1.1 Layers

```text
other app ──SAF──► DocumentsProvider (Java, entry points only)
                        │ JNI (hand-written, E2): queries, reads; one call = one job
our Activity (Java) ────┤ USB permission, the connection's fd, attach/detach
                        ▼
abfs-app (Rust cdylib): registry of open volumes, document ids, rows, errors, poison
                        │ jobs over a channel
                        ▼
engine thread (one, never exits; G18) ── abfs-fs-read: open, stat, readdir, read at offset
                        │ bios
                        ▼
patches 0006-0009: blkdev::submit_bio ─► block_source::bio::submit ─► Aligned<UsbDisk<T>>
                                                                         │ BlockRead
                                         UsbDisk: SCSI over BOT ─────────┘
                                                │ Transport (trait)
                              ┌─────────────────┴──────────────────┐
                        Usbfs (Android/Linux:            UsbSim (host tests: an image file
                        ioctls on the dup'd fd)          as a simulated BOT device, faults)
```

### 1.2 Crates and files

All Rust stays in the one `tools/` workspace, so `scripts/tools-sync.sh` keeps checking one
lockfile against upstream's (a choice, section 7; moving the product out of `tools/` is later).

| Where | What | New or changed |
|---|---|---|
| `tools/block-source/src/usb/` | `scsi.rs` (the command enum and its allow-list, CDB encoding, INQUIRY, capacity and sense parsing), `bot.rs` (CBW/CSW codec, the BOT exchange and recovery over `Transport`), `disk.rs` (`UsbDisk<T>: BlockRead`, its init sequence), `descriptors.rs` (find the BOT interface in the raw descriptors), `usbfs.rs` (`Transport` over usbfs ioctls; `cfg(any(target_os = "android", target_os = "linux"))`) | new module of the existing crate (plan-g10 section 7 put `UsbSource` here) |
| `tools/usb-sim` | `UsbSim: Transport`: a BOT device in software over an image file, with fault injection and a log of every CDB. Test equipment, never linked into the app | new crate (dev-dependency of block-source, dependency of host-smoke) |
| `tools/fs-read` | random access on an open engine: label and UUID, `stat`, `read_dir`, `read_at`, symlink target, by `(subvol, inum)`; the one constructor `open_engine` moves here from smoke-walk | new crate; smoke-walk's walk is rebuilt on it (one job, one place) |
| `tools/android-glue` | what the smoke library and the app share: the engine thread, the poison, the stderr pump, JNI string helpers | new crate, moved out of `tools/android-smoke/rust` (no copy) |
| `tools/app/rust` | `abfs-app`, the app's cdylib: volume registry, document ids, rows, error kinds, the JNI exports | new crate |
| `tools/app/` | Gradle project of the app, package `org.androidbcachefs`: `MainActivity`, `UsbVolumes` (permission, attach/detach), `Provider`, the proxy-fd callback | new Java glue (E8) |
| `tools/android-smoke` | a USB mode for the tablet proof of the read path (session S5) | changed (Java growth, E8) |

### 1.3 Rust and Java

Java does only what has no other entry: `UsbManager.requestPermission`, `UsbManager.openDevice`,
`UsbDeviceConnection.getFileDescriptor()` and `close()`, the `USB_DEVICE_ATTACHED` intent filter
and the `USB_DEVICE_DETACHED` receiver, the `DocumentsProvider` methods, and
`StorageManager.openProxyFileDescriptor` (E5). Each Java method is one call into Rust and back
(code-quality rule 8). Rust parses the USB descriptors, chooses the interface and endpoints,
claims the interface, speaks BOT and SCSI, owns every open volume, builds document ids, cursor rows
(in the projection Java passes) and every error text. The MVP's screen is one status text that Rust
writes; egui comes later (E9).

### 1.4 The JNI surface for USB: fd versus Java bulk transfers

| | A: the fd, ioctls in Rust (recommended) | B: Java's `bulkTransfer` called from Rust |
|---|---|---|
| Path of one read | engine thread ─► `ioctl(USBDEVFS_BULK)` on our `dup` of the connection's fd | engine thread ─► JNI attach ─► `UsbDeviceConnection.bulkTransfer` ─► the same ioctl inside the framework's native code |
| jni-boundary contract | "a USB device to open: the file descriptor of a `UsbDeviceConnection`" is already its row; "no callbacks into Java from engine threads" holds | breaks "no callbacks into Java from engine threads": the read happens inside `bio::submit` on the engine thread (contract change) |
| Seccomp, SELinux | the same syscalls the framework makes for B, from the same process and domain (`untrusted_app`): `ioctl` on the usbfs fd. Not in [seccomp](../probes/seccomp.md): it tested no ioctl. Not measured on the tablet (G24) | the framework's own path, known to work for apps in general; not measured on this tablet either |
| Recovery | `USBDEVFS_CLEAR_HALT` resets the host's toggle with the halt; BOT reset as a class control request (`USBDEVFS_CONTROL`) | Java has no clear-halt call; `controlTransfer` can send `CLEAR_FEATURE(ENDPOINT_HALT)`, whether usbfs then resets the host's data toggle is not checked |
| Copies, threads | one copy (kernel into the bounce or bio buffer) | a Java `byte[]` per transfer and a copy back; the engine thread attached to the JVM for its life |
| Host tests | the `Transport` trait: `UsbSim` on the host, `Usbfs` on Android, same BOT code | the same trait, with a JNI transport that only the tablet can run |
| Dependencies | an ioctl API: rustix's (already a direct dependency of the smoke library on Android, decision 2026-12-19) or libc's; no new crate in the lock (E3) | none new |

Recommendation: **A**. It keeps the contract as it is, keeps all IO on the engine thread without
the JVM, and gives the clear-halt recovery the BOT specification asks for. Its risk is the one B
carries too, that the tablet's policy refuses an ioctl, and S5 measures it first thing (a refused
ioctl is `EACCES` or a SIGSYS; the probe in S5 forks no child, so a SIGSYS shows as a crash in
the log and the script reports it). The ioctls A uses: `USBDEVFS_IOCTL` with
`USBDEVFS_DISCONNECT` (detach the kernel's usb-storage driver), `USBDEVFS_CLAIMINTERFACE`,
`USBDEVFS_BULK`, `USBDEVFS_CLEAR_HALT`, `USBDEVFS_CONTROL`, `USBDEVFS_RELEASEINTERFACE`; and a
`read` of the fd for the descriptors (usbfs returns the device and configuration descriptors).
Whether Android's `claimInterface(intf, true)` makes exactly these calls was read from memory of
the framework, not checked; Rust making them itself does not depend on it.

Rust finding the interface and endpoints itself (from the descriptors) is a contract change: the
contract's row says "the interface and endpoint numbers Java found" (E2).

### 1.5 Threading

- Every engine call runs on the one engine thread (jni-boundary, G18); `abfs-android-glue` owns it.
  A JNI call posts a job and waits, with the timeouts the smoke library already names.
- `UsbDisk` holds its state (fd, the next CBW tag, the sticky failure) in a `Mutex`; one
  `read_blocks` holds it for the whole CBW, data, CSW exchange (block-source: a source that cannot
  overlap reads serializes them). The engine's own threads may read too; the mutex covers them.
- Provider calls arrive on binder threads and block on the engine thread (code-quality rule 9:
  never the main thread). Proxy-fd reads arrive on one `HandlerThread` the provider starts. A long
  file read delays a listing; accepted for the MVP, not measured.
- Each USB transfer has a timeout (named constants; Linux's sd uses 30 s per command, to be
  checked in its source when S2 names them; not measured on sticks).

### 1.6 Lifetime and unplugging

1. Open: the user grants permission (dialog, or the attach intent with "always open"); Java opens
   the connection and passes the fd; Rust `dup`s it (jni-boundary: Java owns what it opened),
   claims the interface, initializes the disk, opens the engine read-only through
   `open_engine`, registers the volume under its root id and returns it. Java then closes nothing
   until close; it notifies the roots URI.
2. Unplug, whichever comes first:
   - a transfer fails with `ENODEV` (or the kernel's equivalent for a gone device; which errno, not
     measured): `UsbDisk` becomes `Gone`, sticky (block-source error model); the engine's read
     fails; the volume is marked gone in the registry;
   - Java's `USB_DEVICE_DETACHED` receiver calls `close(root)` on a worker thread.
3. Close: on the engine thread the engine is exited (`nochanges`: nothing to write; a gone device
   only adds errors, as host-smoke's fault source shows for a file), the source dropped (release of
   the interface, our fd closed, a failure logged), the root removed; Java closes the connection
   and notifies the roots URI. Open proxy fds then fail every read with `EIO`; queries on the
   root's documents throw `FileNotFoundException` (documents-provider *Failure*).
4. A medium change seen while open (UNIT ATTENTION, ASC 0x28, in a card reader) is `Gone` too: a
   retry would read another disk under the same open engine.
5. Process death: Android may kill the app's process when it is in the background and no client
   holds the provider; the roots then vanish and the user opens the app again (G29, E10).

## 2. USB mass storage: BOT and SCSI scope

### 2.1 The device

- Interface class 0x08 (mass storage), subclass 0x06 (SCSI transparent), protocol 0x50 (Bulk-Only
  Transport); one bulk-in and one bulk-out endpoint. Any other subclass or protocol (UAS 0x62, CBI,
  UFI, RBC) is refused as `Unsupported` with the triple in the message (G31). A UAS disk usually
  also has a BOT alternate setting 0; whether the ones tried do is not measured.
- LUN: `GET MAX LUN` (class request 0xFE, IN, one byte; a stall means 0). The MVP reads LUN 0 and
  says how many there are (G28).
- INQUIRY: peripheral qualifier 0 and device type 0x00 (direct access); anything else refused.

### 2.2 Commands: the allow-list

`scsi.rs` has one enum; a CDB is built only from it, so a command outside it cannot be built.
Every one is data-in or no data; the bulk-out pipe only ever carries 31-byte CBWs.

| Command | Opcode | Used for |
|---|---|---|
| TEST UNIT READY | 0x00 | init: wait for the medium, clear a power-on UNIT ATTENTION |
| REQUEST SENSE (fixed format, 18 bytes) | 0x03 | after a CSW status 1 |
| INQUIRY (standard, 36 bytes) | 0x12 | init: device type, vendor and product for the log |
| READ CAPACITY(10) | 0x25 | init: last LBA, block length |
| READ CAPACITY(16) | 0x9E, service action 0x10 | when (10) says 0xFFFFFFFF (2 TiB or more of 512-byte blocks) |
| READ(10) | 0x28 | reads below LBA 2^32 |
| READ(16) | 0x88 | reads at LBA 2^32 and above |

Never built (a test names each opcode and checks no variant has it): every WRITE and VERIFY form,
FORMAT UNIT, UNMAP, WRITE SAME, SYNCHRONIZE CACHE, MODE SELECT, START STOP UNIT, PREVENT ALLOW
MEDIUM REMOVAL, ATA PASS-THROUGH(12/16) (whose payload could write), SEND DIAGNOSTIC, SECURITY
PROTOCOL OUT, WRITE BUFFER. The only control transfers are GET MAX LUN (IN), the BOT reset (no
data) and `CLEAR_FEATURE(ENDPOINT_HALT)` via `USBDEVFS_CLEAR_HALT`; none changes the medium. This
is block-source *Read-only* layer 1 for USB; layers 2-4 (open, bio, one constructor) are the
engine's and unchanged. A disk that needs START STOP UNIT to spin up is not read in the MVP (G31).

### 2.3 Geometry and transfers

- Capacity is last LBA + 1 (READ CAPACITY returns the last block, not the count). Block length must
  be a power of two, at least 512 (`check_geometry`); `blocks * block size` checked by
  `Aligned::new`. Values from the device are input (block-source *Rules*).
- `Aligned` turns any byte range into whole blocks; a 4096-byte disk is the same code as a
  512-byte one.
- Transfer limit (`max_blocks_per_read`): one named constant in bytes, divided by the block size.
  The proposed value is 120 KiB (240 sectors), Linux usb-storage's default `max_sectors` for
  devices below SuperSpeed (to be confirmed in Linux's `drivers/usb/storage/scsiglue.c` when S2
  names it); READ(10)'s 16-bit block count is far above it. Not measured on any stick; S5 logs the
  read speed of the walk once, as a fact, not a gate.

### 2.4 One read, and recovery

A read is CBW (tag from a counter, `bmCBWFlags` 0x80, `dCBWDataTransferLength` = the bytes), the
data-in stage, the CSW. The CSW is checked: 13 bytes, signature 0x53425355, the tag sent, residue
not above the length asked; status 0 good, 1 failed, 2 phase error. The bytes that count are those
the data stage actually delivered: fewer than asked is `Io(Short)`.

| Event | Done | Then |
|---|---|---|
| Stall on data-in (`EPIPE`) | clear halt on bulk-in, read the CSW | per the CSW |
| Stall on the CSW | clear halt on bulk-in, read the CSW once more | still failing: reset recovery |
| CSW invalid (length, signature, tag, residue) or status 2 | reset recovery (BOT 5.3.4: class reset 0xFF, clear halt on bulk-in, then bulk-out) | retry the command once |
| Status 1 | REQUEST SENSE | see below |
| Sense UNIT ATTENTION 0x28 (medium may have changed) | none | `Gone`, sticky (1.6 item 4) |
| Sense UNIT ATTENTION other, NOT READY 04/01 (becoming ready) | retry, at most a named count | then `Io(Sense)` |
| Sense MEDIUM ERROR, other keys | none | `Io(Sense { key, asc, ascq })` |
| Transfer timeout (`ETIMEDOUT`) | reset recovery, retry once | then `Timeout` |
| `ENODEV` (device gone; errno not measured) | none | `Gone`, sticky, never retried |
| Reset recovery fails | none | `Io`, sticky: every later read fails at once with it (a session choice; the contract lets the source decide its retries) |

Every retry and recovery is printed once with the device name (block-source: retries visible in
the source's log; G22 sends stderr to logcat). The MVP does not reset the port (`USBDEVFS_RESET`):
it re-enumerates the device and invalidates the open.

## 3. Testing, without the owner and with the owner

### 3.1 On the host, no hardware

- **Codec tests** (S1): every CDB's bytes against the SCSI and BOT layouts written out in the test;
  CSW parsing for every length 0-13 and each bad field; INQUIRY, capacity and sense parsing of
  short and hostile answers (zero block length, 0xFFFFFFFF, non-power-of-two, overflow): errors,
  never a panic; the allow-list test of 2.2.
- **`UsbSim`** (S2): the BOT device in software over an image file, block size 512 or 4096, with
  faults on a schedule: stall on data or CSW, bad signature or tag, phase error, short data, a
  residue lie, timeout, `ENODEV` from read N on, UNIT ATTENTION (power-on and 0x28), NOT READY
  then ready, capacity lies. It logs every CDB. Unit tests of `UsbDisk` against it: each row of
  2.4.
- **host-smoke through the sim** (S3): every image kind (smoke, compressed, many, encrypted with
  its passphrase) through `Aligned<UsbDisk<UsbSim>>`, at 512 and 4096, gives the manifest the
  image was made with; the CDB log of the whole walk holds only allow-listed opcodes; gone
  mid-walk ends in a clean error; one walk with stalls and a reset recovery in it still matches.
- **What the host cannot test:** the `Usbfs` transport. The dev container has no USB device and no
  privileges for a software gadget (`dummy_hcd` and a mass-storage gadget need module loading).
  S4 keeps `usbfs.rs` thin and checks its ioctl numbers and structure sizes against the uapi
  header `linux/usbdevice_fs.h` of the NDK's sysroot in a host test (how: S4's choice).

### 3.2 On the tablet without a stick (only when the brief says so)

- The android-smoke run as today (no regression).
- S8: the provider over an image file in the debug build (E11): `adb shell content query` on the
  roots and documents URIs. Measured 2026-12-20 ([probes/provider.md](../probes/provider.md)):
  the shell may not (it lacks `MANAGE_DOCUMENTS`); the image root opens (the app's log).

### 3.3 On the tablet with a stick (only with the owner, by a decision naming the stick: E12)

- **S5, the read path on real hardware:** the smoke app's USB mode reads the whole stick through
  the engine; the manifest must equal the one recorded when the stick was made. It also measures
  G24: the ioctls allowed in the app, the kernel driver detached by the claim, what vold and the
  system UI do when the stick is plugged in (G30), the errno and timing when the owner pulls the
  stick during a second walk.
- **S9, end to end:** the provider's root for the stick, its children, each file read through
  `content read` (or the picker) with its sha256 compared to the manifest, and the root gone after
  the owner unplugs it.

### 3.4 What the owner needs

1. **A USB stick** to give over to the tests (its contents are erased): any ordinary USB 2.0 or 3.x
   flash drive, 8-64 GB. Ordinary sticks speak BOT, SCSI transparent. Its model and size go into
   the decision of E12. Optional, for later gaps only: a USB card reader (several LUNs, G28) and a
   USB SSD enclosure (UAS, possibly 4096-byte blocks, G31).
2. **An OTG adapter:** USB-C plug to USB-A socket, sold as "OTG", that carries data (not a
   charge-only adapter). A stick with both a USB-C and a USB-A plug needs none.
3. **adb over Wi-Fi.** If the tablet has one USB-C port (not checked), the stick takes it and adb
   cannot use the cable. Android 11 and later: Developer options, Wireless debugging, "Pair device
   with pairing code"; on the host, where the adb server runs: `adb pair IP:PAIRPORT` (the code
   shown), then `adb connect IP:PORT`; both on the same network. `ADB_SERVER_SOCKET` stays as in
   [android-build](../android-build.md).
4. **A Linux PC with root, to make the stick** (the owner's own action; no session runs these):
   ```sh
   lsblk -o NAME,SIZE,MODEL,SERIAL,TRAN,RM     # before plugging the stick in
   lsblk -o NAME,SIZE,MODEL,SERIAL,TRAN,RM     # after: the new line, TRAN usb, is the stick, /dev/sdX
   sudo umount /dev/sdX?*                      # only if the desktop mounted a partition of it
   sudo wipefs -a /dev/sdX                     # old partition table and signatures off the whole disk
   sudo ./bcachefs format --label=abfs-usb-test --source=TREE /dev/sdX
   sync                                        # then unplug
   ```
   (S3: the procedure as built is [usb-stick](../usb-stick.md): the filesystem label option is
   `--fs_label`, `--label` labels the device; the CLI is in `/var/tmp/abfs/target/release/`.)
   `./bcachefs` is the CLI built at the pin (`scripts/make-test-image.sh` builds it): a newer bcachefs-tools may format an on-disk version the
   pinned engine does not read, so a distribution's package is not a substitute. `TREE` and its
   manifest come from the repository (S3 adds the way to get them, the smoke image's tree plus a
   large file); the manifest is the test's expected result. Whole disk, no partition table (E6).
   No mount is needed. Whether the container's binary runs on the PC's host system is not
   measured; else it is built on the host from the same pin.
5. **On the tablet:** when Android offers to "set up" or format the stick (G30), dismiss it; never
   accept. Not measured whether Android 16 on this tablet offers it.

## 4. The DocumentsProvider

### 4.1 Surface

| Method | Rust call | What |
|---|---|---|
| `onCreate` | none | starts the proxy-fd `HandlerThread`; the library is loaded on first use, off the main thread |
| `queryRoots(projection)` | `roots(projection)` | one row per open volume: id = the filesystem UUID; title = label or UUID; `FLAG_LOCAL_ONLY`; document id of the root directory; `COLUMN_SUMMARY` names the USB device |
| `queryDocument(id, projection)` | `document(id, projection)` | the contract's columns: display name, MIME, size, mtime, flags (none of the writing flags) |
| `queryChildDocuments(parent, projection, sort)` | `children(id, projection)` | the directory's entries, contract filters applied in Rust; `sort` ignored (the picker sorts) |
| `openDocument(id, mode, signal)` | `size(id)`; then `read(id, offset, byte[])` per callback | `"r"` only: `openProxyFileDescriptor(MODE_READ_ONLY, callback, handler)` (E5); any other mode `UnsupportedOperationException` |
| create, delete, rename, move, copy, remove | none | `UnsupportedOperationException` (the base class's default for most; the session checks each) |

- **Document id:** `UUID:subvol:inum`, stable while the volume is open (contract), parsed only in
  Rust. A hard link is the same document under two parents, which SAF allows.
- **Mapping to the engine:** `abfs-fs-read` (S6): `stat(inum)` gives kind, size, mtime (the
  engine's time units converted with the superblock's precision, as the CLI does; to be found in
  S6); `read_dir(inum)` streams dirents; `read_at(inum, offset, buf)` reads file data as
  smoke-walk's `read.rs` does today (G20); the label and UUID from the superblock.
- **MIME:** from the extension (E7).
- **Manifest protection** (G21): the provider `exported="true"`,
  `permission="android.permission.MANAGE_DOCUMENTS"`, `grantUriPermissions="true"`, the
  `DOCUMENTS_PROVIDER` intent filter; authority `org.androidbcachefs.documents`. The launcher
  activity is exported by necessity and does nothing but show the status and ask for permission;
  the attach filter lists mass-storage class 8 only.

### 4.2 Gaps against the contract

| Contract says | MVP | Need |
|---|---|---|
| A symlink is shown as its target only when the target is inside the filesystem | relative targets that stay below the root are resolved (bounded depth); absolute ones are left out, as the mount point is unknown | contract clarification (E7) |
| An encrypted filesystem shows its root with no children until the key is entered in our app | the root is shown (label and UUID from the superblock, which is not encrypted) with no children and a summary "locked"; the MVP has no key entry (no egui yet) | none: as written; key entry later (E9) |
| `FLAG_SUPPORTS_IS_CHILD` if implemented | not set: `isChildDocument` would walk parents | none |
| Mtime | from the engine's inode | S6 finds the conversion |
| Failure: IO error on descriptors after unplug; `FileNotFoundException` on queries | as 1.6 | E2: which exception Rust throws |
| *Checks:* "Its first test lists a root and checks the flags" | S8 (image root on the tablet) and S9 (the stick) | the *Checks* line, a factual correction, in S8 |
| Roots appear and disappear with the open | yes, while the process lives | G29 (E10) |

## 5. Sessions

Each is a fresh session with its own brief, small path-limited commits, docs in the same commit,
the HANDOFF top and a devlog entry, and ends with `scripts/ci.sh` (background, log) exit 0 unless
said otherwise. A device run only when the brief says so.

| # | Session | Builds | Gaps | Gate (besides ci.sh) |
|---|---|---|---|---|
| S1 | g5-s1-scsi | (A) the owner's answers to E1-E13 in decisions.md, as given. (B) `tools/block-source/src/usb/scsi.rs` and `bot.rs`'s codec: command enum and allow-list, CDB bytes, CBW/CSW encode and checked decode, INQUIRY, capacity and sense parsing; pure functions, no IO | G23 | `cd tools && cargo test --locked` (new tests named `usb_`) |
| S2 | g5-s2-bot | `Transport` trait; `UsbDisk<T>: BlockRead` with init (GET MAX LUN, INQUIRY, TEST UNIT READY loop, READ CAPACITY 10/16), reads and the recovery of 2.4; `descriptors.rs` (find the BOT interface; hostile descriptors); `tools/usb-sim` with faults and the CDB log; every row of 2.4 as a test | G23 | tools tests; lint |
| S3 | g5-s3-sim-smoke | host-smoke reads every image kind through `Aligned<UsbDisk<UsbSim>>` at 512 and 4096, manifests equal, CDB log within the allow-list, gone mid-walk clean, a walk with recovery; the stick's tree and manifest from `make-test-image.sh` (a kind or an option; the script never touches a device); `docs/usb-stick.md`, the owner's procedure of 3.4; block-source *Checks* (factual) | G23, G14 | `scripts/host-smoke.sh` |
| S4 | g5-s4-usbfs | `usbfs.rs`: `Transport` over the dup'd fd (the ioctls of 1.4, errno to error kind, timeouts), interface claim and release, descriptor read; ioctl numbers and struct sizes checked against the NDK's `linux/usbdevice_fs.h`; the ioctl API dependency as E3 decides; licences.md if anything changed | G23 | `scripts/android-build.sh`; `scripts/licences.sh` |
| S5 | g5-s5-usb-tablet | the smoke app's USB mode: Java asks permission for the attached mass-storage device and passes the connection's fd; Rust builds `UsbDisk<Usbfs>`, walks it with smoke-walk, writes the manifest; `scripts/usb-smoke.sh` (adb over Wi-Fi, compares with the stick's manifest, then a second walk during which the owner unplugs: a clean error, the app alive). Measures G24 and G30 into `docs/probes/usb.md` | G24, G30 | `scripts/usb-smoke.sh` exit 0 on the tablet with the owner's stick (E12), run only with the owner present |
| S6 | g5-s6-fs-read | `tools/fs-read`: `open_engine` moved from smoke-walk, `Volume { label, uuid, stat, read_dir, read_at, read_link }`; smoke-walk's walk rebuilt on it (the manifests unchanged); tests by `FileSource` and by `UsbSim` | G25 | `scripts/host-smoke.sh`; tools tests |
| S7 | g5-s7-app-core | `tools/android-glue` moved out of the smoke library (engine thread, poison, stderr pump, JNI helpers), the smoke library on it; `tools/app/rust` (`abfs-app`): registry, ids, projection rows, symlink and type filters, MIME (E7), error kinds and exceptions (E2), the JNI exports; jni-boundary.md as E2 decides | G25, G26, G11 | tools tests (registry and rows against `FileSource` and `UsbSim`, a forced panic poisons: G11's missing test); `scripts/android-build.sh` |
| S8 | g5-s8-provider | `tools/app/`: `MainActivity`, `UsbVolumes`, `Provider`, the proxy callback; manifest protection (4.1); the debug image root (E11); android-build.sh builds both APKs; Android lint in a script if it runs offline with the locked artifacts (G16), else G16 says why; documents-provider.md *Checks* (factual) and the E7 clarification | G26, G21, G16 | `scripts/android-build.sh`; `scripts/licences.sh` (Java lines, E8); on the tablet only if the brief says: `content query` on the image root |
| S9 | g5-s9-e2e | `scripts/usb-provider-smoke.sh`: with the stick (owner present), the root listed, all documents walked through the provider, each file read with `content read` and hashed against the manifest, an open of mode `"w"` refused, the root gone after unplug; ROADMAP goal 5 checked, works.md | G26, G24 | the script exit 0 on the tablet (E12); ROADMAP goal 5 |
| S10 | g5-review | code-quality review of goal 5's code against code-quality.md, as goal 4 did; findings recorded, fixed in small briefs | | review only |

S1-S4 and S6-S7 need no device and no owner beyond E1-E4. S5 can run as soon as S4 is in and the
owner has made the stick; S6-S8 do not wait for S5.

## 6. Decisions for the owner

Recommendation first. Contract changes are marked **Contract change**.

| # | Question | Recommendation | Alternatives | Needed by |
|---|---|---|---|---|
| E1 | How Rust talks to the USB device (1.4) | A: the connection's fd, usbfs ioctls from Rust (contract row as it is) | B: Java's `bulkTransfer` called from the engine thread (**contract change**: "no callbacks into Java from engine threads" goes) | S1 |
| E2 | **Contract change, jni-boundary.md.** (a) The boundary for goal 5 is hand-written over jni-sys: uniffi's Android bindings are Kotlin with JNA (decision "drop Kotlin"; G15's licences); "generated with uniffi where it can" becomes "hand-written over jni-sys, one exception type per Android's expectation". (b) The USB row: Java passes the fd only; Rust reads the descriptors and finds the interface and endpoints (rule 8). (c) New calls: open a USB device, close, roots, document, children, size, read at offset, status text. (d) Errors: Rust throws what Android expects at each entry (`FileNotFoundException` in queries, `ErrnoException(EIO)` in proxy reads, `UnsupportedOperationException`), the contract's kind in the message; the contract's "one type" goes | (a)-(d) as stated | (a) a third-party Java generator for uniffi (with JNA in the APK: G15); (b) Java finds the endpoints (contract row as it is); (d) one `EngineException`, mapped in Java | S7 (S1 records it) |
| E3 | The ioctl API for `usbfs.rs` | rustix's ioctl API, the crate already a direct dependency of the smoke library on Android (decision 2026-12-19), now also of `tools/block-source` on Android and Linux; no new crate in the lock (checked by licences.sh) | libc (also in the tree); raw `syscall` (no) | S4 |
| E4 | New crates of section 1.2 in the `tools/` workspace (`usb-sim`, `fs-read`, `android-glue`, `app/rust`) and the app at `tools/app/`, package `org.androidbcachefs` | yes; moving the product out of `tools/` is a later, separate change | a top-level `app/` with a second Cargo workspace (a second lockfile for tools-sync to check) | S2 |
| E5 | How `openDocument` gives a descriptor | `StorageManager.openProxyFileDescriptor` (API 26): seekable, reads on demand; the system serves it through its own appfuse, not a FUSE of ours | a pipe (`ParcelFileDescriptor.createReliablePipe`) fed by Rust: not seekable, so many viewers fail | S8 |
| E6 | Partitioned sticks | MVP reads a whole-disk filesystem only (the stick of 3.4); MBR and GPT read-only parsing right after goal 5, as its own session (G27) | parse MBR and GPT within goal 5, before S9 | S5 |
| E7 | **Contract change, documents-provider.md:** symlinks: "inside the same filesystem" made exact: a relative target that resolves below the root, at most 40 links deep; absolute targets left out. MIME from the extension in Rust (a small table, `application/octet-stream` otherwise) | as stated | MIME by Java's `MimeTypeMap` (Android's table, but a lookup in Java against rule 8); all symlinks left out in the MVP (also a contract change) | S7 |
| E8 | Java growth (AGENTS section 2): the smoke activity's USB mode (S5), and in the app `MainActivity`, `UsbVolumes`, `Provider`, the proxy callback (S8): about four files, every method one call into Rust; no Java library in the APK | accept, reported by `scripts/licences.sh` as now | a single Java file holding all four | S5 |
| E9 | The MVP's UI | a status text written by Rust (plugged disks, open volumes, errors), no egui; egui with key entry and a file view in a later goal | egui in goal 5 (a large new dependency tree: licences, APK size) | S8 |
| E10 | Keeping the process alive while a stick is open (G29) | none in the MVP; measure in S9 whether the roots survive the picker and another app in front | a foreground service of type `connectedDevice` (more Java, a permission, a notification) | S8 |
| E11 | A debug-build-only root from an image in the app's files directory, started over adb, so the provider is tested on the tablet without a stick | yes, debug build only, the image pushed as android-smoke does | no image root: every provider test needs the stick and the owner | S8 |
| E12 | The device for S5 and S9 (AGENTS 1.2, test-images: "only the owner opens a device, by a decision") | a decisions.md entry naming the stick (model, size), made by the owner as in 3.4, read only by the app, for S5 and S9 | none | S5 |
| E13 | The order | as section 5; S10 before goal 5 is called met | goal 5 met at S9, review after | S9 |

Contract changes asked, in one list: jni-boundary.md (E2 a-d; E1 only if B); documents-provider.md
(E7 symlink wording; *Checks* as a factual correction in S8). block-source.md: none (its *Checks*
for USB, factual, in S3). test-images.md: none required; its "Real USB disks" section points to
`docs/usb-stick.md` as a factual addition in S3, or stays as it is (owner's choice).

## 7. Choices made here (not owner decisions)

- The USB code is a module of `tools/block-source` (plan-g10 said so), not a crate of its own.
- `UsbSim` is a crate, not a module of host-smoke: `tools/block-source`'s unit tests need it too
  (g10-s3 put the fault source in host-smoke because only host-smoke used it).
- A UNIT ATTENTION for a medium change is `Gone`, and a failed reset recovery is a sticky `Io`:
  both keep the engine from reading another disk, or a wedged one, under an open filesystem.
- One LUN, one device per volume: a bcachefs spread over several USB disks is G32.
- Not measured, and measured where: the ioctls allowed in an app (S5), the errno on unplug (S5),
  read speed and the transfer limit's effect (S5, logged once), whether the shell user can query
  the provider (S8), process lifetime (S9), the tablet's USB-C port count (the owner).
