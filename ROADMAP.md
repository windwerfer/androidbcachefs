# Roadmap

Goals as checkable gates, in order. A goal is met when its gate has run and passed, recorded in
[docs/works.md](docs/works.md) with the command. Only these goals; nothing that needs root, and no
long shots. No time estimates.

## Goals

### 1. The engine compiles for Android
- [x] `scripts/android-check.sh` exits 0: bcachefs-kernel type-checks for `aarch64-linux-android`
  (API 29, NDK r27c). Met 2026-12-15, the first run of the script as a whole; its steps passed
  one by one on 2026-12-14 ([works](docs/works.md)).

### 2. Host smoke test
- [x] On the host, the engine opens a bcachefs image file read-only by path, lists every directory
  and reads every file, symlink and name right; the image is unchanged; hostile copies give an
  error or the right tree. `scripts/host-smoke.sh` exits 0, met 2026-12-15 ([works](docs/works.md)).
- [x] The same through the [block-source](docs/contracts/block-source.md) trait: every image kind
  read through `FileSource` (patches 0006-0008), the same manifest as by path. `scripts/host-smoke.sh`
  exits 0, met 2026-12-18 ([works](docs/works.md)). Android through the trait (G10 S4):
  android-smoke.sh exit 0 on the tablet, 2026-12-19 ([works](docs/works.md)).

### 3. Android smoke test
- [x] The same in an app on the owner's tablet over adb, from an image file, without the hostile
  copies of goal 2 (the app read only the good image). No emulator.
  `scripts/android-smoke.sh` exits 0, twice in a row, met 2026-12-15 on the Lenovo TB336FU,
  Android 16 ([works](docs/works.md)).
- [x] It includes the two Android patches of G1: `blkdev.rs` takes synchronous IO without trying
  `IoUring::new`; `request_key` in `keyring.rs` returns ENOKEY without calling `keyctl` (and
  `revoke_key` in `checksum.rs` is covered); the app passes keys directly. They are proven by
  this test, not separately: patches 0004 and 0005 are in the engine that ran, with no SIGSYS.
  The test image is unencrypted, so 0005's path is built in but not reached.

### 4. Code-quality review
- [x] Only after goals 2 and 3 pass: a dedicated review session against
  [docs/contracts/code-quality.md](docs/contracts/code-quality.md). Findings are recorded and fixed
  in small briefs. Recorded 2026-12-19 in
  [docs/agents/review-goal4.md](docs/agents/review-goal4.md); fixed by 2026-12-19 apart from
  finding 45 (a nit in the patch series), deferred to the upstream offer, and the findings recorded
  as gaps (G11, G21).

### Before goal 5: CI and an upstream canary
Moved here from "before goal 2" by the owner on 2026-12-16 ([decision](docs/agents/decisions.md),
"roadmap order"): goals 2 and 3 were met without it, by waiver. The owner wants to know the
project better before contacting upstream; the canary script is built now and runs locally.
- [x] CI runs the gates of [AGENTS.md](AGENTS.md#3-gates). For now the CI is local:
  `scripts/ci.sh` runs the 7 gates that need no device, "passed: 7 gates" at d76d41d on
  2026-12-19 ([works](docs/works.md#ci)). Hosted CI runs on GitHub since the owner pushed
  ([gaps](docs/gaps.md) G9).
- [x] A canary builds against upstream's newest commit and warns; it does not fail the build
  ([gaps](docs/gaps.md) G9). `scripts/upstream-canary.sh`, run locally, exit 0 on 2026-12-19
  at e30c4b3: upstream HEAD 66f0d49, 0 commits after the pin
  ([works](docs/works.md#upstream-canary)).

### 5. USB OTG read-only MVP
- [x] A normal app reads a bcachefs USB OTG disk through the Android USB host API (SCSI over USB
  bulk, in Rust) and shows it to other apps through the
  [DocumentsProvider](docs/contracts/documents-provider.md), read-only. On the owner's tablet
  ([works](docs/works.md#usb-smoke-test)): `usb-smoke.sh` walk and unplug passed 2026-12-20
  09:36Z and 09:38Z (15 entries equal to the stick's manifest, the pull a clean error);
  `usb-provider-smoke.sh --phase image` exit 0 12:03Z and `--phase both` exit 0 12:27Z on the
  owner's stick ([works](docs/works.md#provider-smoke-test): root flags 18, 15 entries walked and
  read through the provider equal, every write mode refused, the root gone after the unplug).
  Review S10 (E13) in [review-goal5](docs/agents/review-goal5.md), 27 findings settled by
  2026-12-21: fixed (A c23544b, B 9a559b2, C, D, E, F dda1933), 16 and 17 as gaps G35 and G20, 9
  and 22 as the findings asked. After the fixes, in the dev container on 2026-12-21 at dda1933:
  lint, `cargo test` in tools/ (158 passed, 2 ignored), android-check, android-build (Android lint
  no issues), host-smoke, docs-check all exit 0. The fixes of A and B have not run on the tablet
  (`Provider.release` runs only there); G26 closed.

### 6. Minimal GUI
Owner decision 2026-12-20 ([decisions](docs/agents/decisions.md), "after goal 5"). The gate
commands are set by the goal 6 plan, not yet written.
- [ ] The app shows each volume's filesystem status: clean or damaged.
- [ ] It names an NTFS or exFAT filesystem or a partition table on the stick, if this is small;
  otherwise this becomes a roadmap item of its own. Detection only: reading other filesystems is
  no goal.
- [ ] The log and the errors can be exported.
- [ ] A settings gear at the top right.
- [ ] A button opens the volume in the system file picker.
- [ ] A note when a stick was not removed safely, with the time up to which everything was saved.

### Beside goal 6
- [ ] Partition tables ([gaps](docs/gaps.md) G27): the MVP reads whole-disk sticks only (E6);
  read-only MBR and GPT parsing comes later.
- The stick belongs to the app (G30): the app takes over the stick and detaches the kernel's
  usb-storage driver from it; no NotificationListenerService in the MVP (owner decision
  2026-12-20). `tools/block-source` unbinds the kernel's driver when it claims the interface
  (`usbfs.rs`); no new work is planned for this.
- [ ] Shared test images: the generator moves to the shared repository
  `windwerfer/bcachefs-test-images` (made by the winbcachefs project). Our
  `scripts/make-test-image.sh` kinds map to its rows: smoke to `smoke`, compressed to
  `smoke-zstd`, encrypted to `smoke-encrypted`, many to `smoke-many`, usb-stick to `usb-stick`
  (`links` has no row yet). Adopted later, by its own session. State read there on 2026-12-22 at
  aa73c5c: the five rows and a profile `android` exist, and their manifests in our format
  (`bti manifest --format abfs`) equal ours byte for byte. For the switch: `clear-key.img` is
  `ROW-clear-key.img`, `KIND.manifest` is `ROW.abfs.manifest`, and the image's sha256 is in
  `index.json`. Rows we asked for that are still to come there: partitioned images (GPT and MBR,
  for G27 and the detection of goal 6), a directory with one damaged entry (G35), symlink edge
  cases (`links`). Subvolumes, snapshots and older on-disk versions (G19) are there already.
- If the owner formats the test stick again, it is made 5 GB ([usb-stick](docs/usb-stick.md)).
- [ ] Damaged files ([plan-damage](docs/agents/plan-damage.md), decisions of 2026-12-23), in this order: files that are damaged
  and files that cannot be verified are recognised, fail in the normal entry and are counted apart; the rescue entry with
  zeroes, then with ignored checksums; "check this disk"; the list with view and download; all of it as one zip.
- Later, wanted by the owner (2026-12-23), no goal of its own yet: read an older state of the disk when the newest is
  damaged; its files are named `photo.recovered-DATE.jpg` ([decision](docs/agents/decisions.md)). First to find out: how
  far back `journal_rewind` goes and whether it works read-only.
- Later, wanted by the owner (2026-12-23), after the recovery of damaged files, no priority: getting deleted files back,
  by the same way as the older state ([decision](docs/agents/decisions.md)). Read only, like everything else.
