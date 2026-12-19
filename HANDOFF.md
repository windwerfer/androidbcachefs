# HANDOFF

Current state only, at most 60 lines (AGENTS.md section 10). History is in
[docs/agents/devlog.md](docs/agents/devlog.md).

## For the manager (NEED_MANAGER)
- **block-source.md *Read-only* layer 5** says neither source holds a write handle. The usbfs fd
  is open for writing, as usbfs needs (recalled, not checked), so smoke-walk skips the fdinfo check
  for a USB source (8f3afe4). Layer 5 needs a USB sentence (a contract change, not made).
- **jni-boundary.md** (S7, E2): the smoke app now has two more hand-written calls, `runUsbSmoke`
  and `usbNotOpened` (b88fdcd). "Adding a kind of call is a change to this contract": record them
  when S7 rewrites the contract.
- **AGENTS.md section 3** has no row for `scripts/usb-smoke.sh` (a device gate like android-smoke);
  not added.

## For the owner
- **Hardware for S5 and S9:** the E12 stick made as `docs/usb-stick.md` says; an OTG adapter that
  carries data; adb over Wi-Fi. If Android offers to set up or format the stick, decline (G30).
- **Linux constants still unverified** (choices 2026-12-19): usb-storage `max_sectors` 240,
  `SD_TIMEOUT` 30 s, `SD_MAX_RETRIES` 5, GET MAX LUN 10 s, reset 5 s.
- Still open from before: CI local only (G9); finding 45; `Aligned` upstream (D3); minSdk in
  `android-ndk.sh`; AGP's Kotlin Gradle plugin; the app crashes if the library does not load; B11;
  upstream `format --source` passphrase bug; G15; G2.

## State: session g5-s5a-usb-tablet (stopped by the usage limit)
- **Committed:**
  - 7802f22 usbfs prints the errno of a gone device (G24)
  - 8f3afe4 `smoke-walk::read_source` takes `Option<identity>`; None skips the fdinfo check
  - b88fdcd smoke app USB mode: Java (`mode=usb`, `walks`) gets permission for the one device
    with class 8, subclass 6, protocol 0x50, then passes the fd. Rust opens
    `Aligned<UsbDisk<Usbfs>>` and walks it N times, logging each walk's time. A failure gives
    `engine: walk K of N, failed after T s: ...`. `usbNotOpened` reports why no device was opened.
    android-build.sh checks the 3 exports. Also adds 3 tests and a direct dependency on the
    `bcachefs-kernel` path crate (lock: 1 line).
  - c9bec02 `scripts/usb-smoke.sh` (`--phase walk|unplug|both`, `--serial`, `--walks`, `--keep`,
    `--expect`) and its section in `docs/android-build.md`
- **Uncommitted:** nothing (only `tools/target/`, not ours).
- **Ran (dev container, 2026-12-19):**
  - `scripts/android-build.sh`: exit 0 (log `/var/tmp/abfs/logs/android-build-g5-s5a.log`)
  - tools tests: 105 passed, 1 ignored (log `/var/tmp/abfs/logs/tools-test-g5-s5a.log`)
  - `scripts/lint.sh`: ok
  - usb-smoke.sh argument errors only (no adb call)
- **Not run:** `scripts/ci.sh`, `scripts/docs-check.sh`. Nothing ran on the tablet: the image-mode
  regression (`android-smoke.sh`) and `usb-smoke.sh` are both untested there.

## Exact next step
1. Make the two owner-approved contract edits:
   - `docs/contracts/block-source.md` *Checks*, line 94: replace "The USB source's tests come
     with goal 5." with the S3 line ("USB source on the host (goal 5): `UsbDisk` over a simulated
     BOT device ... a walk with recoveries (`scripts/host-smoke.sh`).", text in git show
     a483698:HANDOFF.md), plus a revision-history row.
   - `docs/contracts/test-images.md` *Real USB disks*: a pointer to `docs/usb-stick.md` (owner
     approved 2026-12-19), plus a revision-history row and an updated "Last updated" line.
2. Update works.md, G23/G24/G30, the plan-goal5 status (S5 built, not run), and choices.md: no fd
   check for USB, the walks loop (1000 in the unplug phase), `usbNotOpened`, Java's device filter,
   receiver flags.
3. Run `scripts/ci.sh` (log `/var/tmp/abfs/logs/ci-g5-s5a-usb-tablet.log`) and
   `scripts/docs-check.sh`, then commit.
4. Then: run `scripts/usb-smoke.sh` on the tablet with the owner, and record G24 and G30 in
   `docs/probes/usb.md`.
