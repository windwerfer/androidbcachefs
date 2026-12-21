# The test USB stick: how the owner makes it

The procedure of [plan-goal5](agents/plan-goal5.md) section 3.4, for the stick named in decision
E12 ([decisions](agents/decisions.md): a Generic USB flash drive, 60 GB, 122,880,000 blocks of 512
bytes). Everything that writes to the stick is the owner's own action on the owner's Linux PC
with root; no session runs it (AGENTS 1.2, [test-images](contracts/test-images.md)). The app
only reads the stick, in plan sessions S5 and S9.

## 1. The tree and its manifest (dev container, no device)

```sh
scripts/make-test-image.sh --kind usb-stick
```

writes `/var/tmp/abfs/images/usb-stick/`: `tree/` (the smoke tree and `large-128m.bin`, 128 MiB
and 4097 bytes of fixed pseudo-random data), `usb-stick.manifest` (the expected result of S5 and
S9), and an image of the same tree, which `scripts/host-smoke.sh` reads through the simulated
stick (`usb-stick-usb-512`, `usb-stick-usb-4096`). The script writes only files. The tree's
bytes are the same on every run, so the manifest is too.

The CLI built at the pin is `/var/tmp/abfs/target/release/bcachefs` (the scripts set
`CARGO_TARGET_DIR=/var/tmp/abfs/target`). A newer bcachefs-tools may format an on-disk version
the pinned engine does not read: a distribution's package is no substitute.

## 2. To the PC

Copy, as one archive so the symlink `link-to-hello` stays a symlink:

```sh
tar -C /var/tmp/abfs/images/usb-stick -cf usb-stick.tar tree usb-stick.manifest
tar -C /var/tmp/abfs/target/release -rf usb-stick.tar bcachefs
tar -C scripts -rf usb-stick.tar tree-manifest.py
```

On the PC, in a new directory: `tar -xf usb-stick.tar`, then check the copy:

```sh
python3 -I tree-manifest.py tree | diff - usb-stick.manifest && echo same
```

Whether the container's `bcachefs` runs on the PC is not measured: it links the system's
libblkid, liburcu, zlib, lz4, zstd, xxhash and glibc. If it does not start, build it on the PC from
this repository at the same commit (`scripts/apply-patches.sh`, then
`cd bcachefs-tools && cargo build --locked --release --bin bcachefs`).

## 3. Format the stick (the owner, on the PC, as root)

```sh
lsblk -o NAME,SIZE,MODEL,SERIAL,TRAN,RM     # before plugging the stick in
lsblk -o NAME,SIZE,MODEL,SERIAL,TRAN,RM     # after: the new line, TRAN usb, is the stick, /dev/sdX
sudo umount /dev/sdX?*                      # only if the desktop mounted a partition of it
sudo wipefs -a /dev/sdX                     # old partition table and signatures off the whole disk
sudo ./bcachefs format --fs_label=abfs-usb-stick --source=tree /dev/sdX
sync                                        # then unplug
```

- If the stick is formatted again, it is made 5 GB (owner decision 2026-12-20); how is the
  owner's call, and this procedure is updated with it.
- The stick of E12 shows in `lsblk` as about 58.6G (62,914,560,000 bytes; `lsblk` counts GiB).
  Any other size means another disk: stop.
- The whole disk, no partition table (decision E6); no mount is needed.
- `--fs_label` is the filesystem's label. Plan 3.4 wrote `--label`, which in `bcachefs format` is
  the label of the device, not of the filesystem.
- Nothing else is put on the stick: the manifest is all of what S5 expects to read.

## 4. On the tablet

- Needs an OTG adapter that carries data (USB-C plug, USB-A socket), unless the stick has a USB-C
  plug, and adb over Wi-Fi if the stick takes the only USB-C port (plan-goal5 3.4 items 2-3).
- If Android offers to "set up" or format the stick (G30), dismiss it; never accept. On the
  TB336FU with Android 16 it did not offer it ([probes/usb.md](probes/usb.md)).
