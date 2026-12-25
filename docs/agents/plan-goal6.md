# Plan goal 6: a minimal GUI

> **Status:** plan; S1 and S2 are built (2026-12-24), S1 without the open option `errors`, S3 is written (2026-12-24), S4 to S6 (2026-12-25), the script of S7 (2026-12-25); the rest waits for the owner's answers (section 8) · **Written:** 2026-12-22 ·
> **Pin:** `66f0d49` · **Gaps:** G15, G16, G17, G21, G22, G27, G29, G30, G35 ([gaps](../gaps.md)) ·
> **Contracts:** [jni-boundary](../contracts/jni-boundary.md),
> [documents-provider](../contracts/documents-provider.md),
> [code-quality](../contracts/code-quality.md)

Goal ([ROADMAP](../../ROADMAP.md) 6): the app shows each volume's state, names a foreign filesystem or a
partition table, exports its log, has a settings gear, and opens a volume in the system's file browser.
Fixed before this plan: Rust and egui, no Kotlin, minimal Java, read-only, arm64, whole-disk sticks.

What was tried is in section 7. A fact marked *not measured* or *not checked* is one nobody has proved.

**In short:** our own Activity with Android's `GLSurfaceView`, one native call per frame, egui drawn with
OpenGL ES. egui **0.34.3** (since then decided: 0.38.1 with a stand-in of ours, [decision](decisions.md), 2026-12-22), not the newest: every version from 0.35 on needs a crate that is
Apache-2.0-only, which does not fit our GPL-2.0-only engine. No Java library, no bundled font.

## 1. The parts

### 1.1 How egui gets on the screen

| | A: own Activity, `GLSurfaceView` (recommended) | B: `NativeActivity` | C: `GameActivity` |
|---|---|---|---|
| What it is | an Android framework view that owns the surface, the EGL context and a render thread; it calls Java's `onDrawFrame`, which makes one call into Rust | a framework Activity that hands the window and input queue to a native main loop | the same idea from Google's games library |
| Java library in the APK | none | none | `androidx.games:games-activity`, Apache-2.0 (its POM), and AppCompat: ruled out by our licence |
| Rust crates beside egui | none: `egui_glow` and one foreign function, `eglGetProcAddress` from the system's `libEGL.so` | `android-activity` (MIT OR Apache-2.0) with `ndk`; the usual glue on top, `winit`, is **Apache-2.0 only**, and `eframe` uses it, so we would write the glue ourselves | the same |
| Our `MainActivity`, `UsbVolumes` | stay as they are | the Activity must become a `NativeActivity` subclass; its USB intents still need Java | the same |
| Direction of calls | Java calls Rust, as [jni-boundary](../contracts/jni-boundary.md) wants | Rust runs the loop and must call into Java to open the file browser or share: against the contract | the same |
| Text entry | none for free (not needed, section 6) | none for free | built in |

**Recommendation: A.** The least new code, no new Java library, and the contract's shape stays: each call
is one Java method into Rust and back. `GLSurfaceView` is not marked deprecated in Android 16's source and
joins its render thread when the view goes away. **Renderer:** `egui_glow` over OpenGL ES. `wgpu` was not
examined further: it is far larger than two screens need.

### 1.2 Beside the provider and the engine thread

```text
main thread        MainActivity, touch events ──queueEvent──┐
render thread      GLSurfaceView ── draw() ─► tools/app/rust ui ─► egui ─► egui_glow
                                                  │ reads a snapshot, never waits
abfs-work thread   UsbVolumes: open, close ──┐    ▼
binder threads     Provider: rows, reads ────┴─► engine thread ─► writes the snapshot
```

- **The render thread never asks the engine thread.** Today `api::status()` runs on the engine thread
  (`tools/app/rust/src/api.rs`) and may wait up to `REPLY_TIMEOUT`, 600 s (`tools/android-glue/src/lib.rs`)
  while a stick opens. Instead the app keeps a snapshot (volumes, states, last failure, "opening ...") that
  opens, closes and failed reads update and the screen copies under a short lock.
- The UI's state lives in the process, not in the Activity (G21): a rotation loses nothing. OpenGL objects
  live on the render thread and are rebuilt when `onSurfaceCreated` says the context is new.
- The screen draws only when something changed: a touch, a changed snapshot, or a delay egui asked for.
- **A panic in UI code** would, by today's contract, poison the engine and so cut off other apps reading
  the stick. UI code touches no engine state, so the plan catches it separately: the screen shows Android's
  plain text instead, the provider goes on. That is part of the contract change (Q2).

### 1.3 What the platform asks of the screen

| Topic | Plan |
|---|---|
| Insets | with targetSdk 36 on Android 16 an app cannot opt out of drawing below the system bars (Android 16 behaviour changes); Java passes the bar and cut-out insets, egui takes them as `RawInput::safe_area_insets` (in 0.34.3) |
| Dark mode | Java passes night yes or no; egui's `system_theme` |
| Text size, density | Java passes density and font scale; Rust sets pixels per point and scales the text styles. Android 14's non-linear scaling is not copied |
| Rotation, split screen | handled by the Activity itself (`configChanges`), the view reports its new size. Tablets ignore orientation locks at targetSdk 36, so both shapes must work |
| Back | on Android 16 `onBackPressed` is no longer called at targetSdk 36 unless the manifest opts out (`enableOnBackInvokedCallback="false"`, called temporary). Plan: the settings screen has its own back arrow; the system's Back is handled with `OnBackInvokedCallback` from API 33 and `onBackPressed` below |
| Fonts | the device's own: `/system/fonts/Roboto-Regular.ttf` is in Android 10's font list, else the first font from the NDK's font iterator (API 29). Whether vendors remove Roboto: not measured. With no font at all the plain text view is shown |
| Accessibility | egui draws pixels, so TalkBack sees one view. First version: the view's description is the whole status text, but the buttons cannot be reached by TalkBack. Full support exists as `accesskit_android` (0.7.3 fits egui 0.34.3's accesskit 0.24; MIT OR Apache-2.0), at the cost of the `jni` crate and Java code embedded in the library (Q7) |
| Keyboard, D-pad | not handled in the first version |

## 2. Dependencies and licences

**The engine is GPL-2.0-only.** `COPYING` is GPL version 2; 705 SPDX lines in the engine tree say
`GPL-2.0`, the old name of "only"; the other lines name MIT, BSD or Apache-with-a-choice, and none says
"or later". The FSF's licence list says Apache-2.0 is compatible with GPL version 3 and **not** with
version 2. So a crate that offers only Apache-2.0 cannot be linked in.

| Crate | Version | Licence | Verdict |
|---|---|---|---|
| egui, epaint, emath, ecolor, egui_glow | 0.34.3 (2026-05-27), needs Rust 1.92 | MIT OR Apache-2.0 | fits; our Rust is 1.100.0 |
| the same | 0.38.1 (newest, 2026-12-15), needs Rust 1.95 | MIT OR Apache-2.0 | the crate fits, its tree does not: next row |
| unicode-general-category | 1.1.0, required by epaint 0.35.0, 0.36.0, 0.37.0 and 0.38.x | **Apache-2.0 only** | does not fit |
| ab_glyph | required by epaint 0.33.3 | **Apache-2.0 only** | does not fit, so nothing older than 0.34 either |
| winit | 0.30.13, used by eframe and egui-winit | **Apache-2.0 only** | not used |
| glow | 0.17.0 | MIT OR Apache-2.0 OR Zlib | fits |
| self_cell | 1.3.0 | Apache-2.0 OR GPL-2.0-only | fits, by the GPL-2.0 choice |
| foldhash | 0.2.0 | Zlib | fits (FSF: compatible) |
| skrifa, vello_cpu, kurbo, accesskit and the rest | as resolved | each offers MIT | fit |
| epaint_default_fonts | 0.38.1 read | includes `OFL-1.1` and `Ubuntu-font-1.0` fonts | **left out** (feature `default_fonts` off) |

- **Fonts:** egui's bundled fonts include Ubuntu-Light, whose own licence says it cannot be released under
  any other; its fit with GPL-2.0 was not settled. Using the device's fonts avoids the question.
- **`Cargo.lock`:** 39 more entries, none of the engine's changed, if `kurbo` is held at 0.13.1; 0.13.2
  asks for a newer `smallvec` than the engine's lock, which `scripts/tools-sync.sh` refuses. egui 0.38
  asks for a newer `log` and `smallvec`, so it would also mean growing lock patch 0010.
- **A hole in today's check:** `tools/deny.toml` allows plain `Apache-2.0`, so `cargo deny` would pass an
  Apache-only crate, and `scripts/licences.sh` only prints. Step S4 removes `Apache-2.0` from the list
  (a crate with a choice still passes by its MIT) and makes `licences.sh` fail on such a crate. Expected to
  pass with today's crates by [licences](../licences.md); not run, as `cargo deny` is not in the container.
- **Later egui versions:** possible with a small replacement of our own for `unicode-general-category`
  (epaint uses it for one question, "is this a combining mark"; `unicode-properties`, MIT OR Apache-2.0
  and Unicode-3.0, answers it). Not needed now (Q1).
- **Library size**, stripped, in the experiment: 9.2 MB with egui, 7.0 MB without. The library additionally
  needs the system's `libEGL.so`, a new entry in `NEEDED_OK` of `scripts/android-build.sh`.
- No Java library. `docs/licences.md` is updated in the step that adds the crates.

## 3. The Java it needs

All of it goes to the owner as Java growth (AGENTS.md section 2). No line counts are promised.

| File | What | Why not Rust |
|---|---|---|
| `UiView.java`, new | a `GLSurfaceView`: passes size, insets, density, font scale, night mode and touches to Rust; `draw()` once per frame; then does what Rust asked for | the view, its touches and its insets reach an app only through a Java view |
| `MainActivity.java`, grows | shows `UiView` instead of the text; Back; starts the file browser and the share sheet | `startActivity` and Back are Activity methods |
| `UsbVolumes.java`, grows a little | tells Rust when the user refused access or Android gave no connection (today both return silently), and asks for a redraw after every open and close | the answers arrive as Java broadcasts |
| `AndroidManifest.xml` | `configChanges`, Back | |

New native methods, all new rows in the contract (Q2). Names are proposals:

| Call | Does |
|---|---|
| `UiView.created()` | a new OpenGL context: rebuild what lives in it |
| `UiView.draw(width, height, density, fontScale, night, insets)` | one frame; answers when to draw again and whether an action waits |
| `UiView.touch(action, pointer, x, y)` | one touch, on the render thread |
| `UiView.action()` | the waiting action as text: open root ID, or share the report |
| `MainActivity.report()` | the text to share |
| `UsbVolumes.notOpened(device, reason)` | why a plugged device is not open |
| `MainActivity.status()` | stays: the plain-text fallback and the view's description |

Rust still never calls into Java: it answers, and Java acts. Every call stays off the main thread. Android
lint treats warnings as errors; a view that handles touches itself meets its `ClickableViewAccessibility`
check, to be satisfied, not switched off. The formatter question of G16 comes up again with this growth.

## 4. The ROADMAP items

### 4.1 Clean or damaged

**What we can honestly say.** The app reads the superblock and opens the filesystem without writing and
without a full check. It can report what the disk says about itself and what went wrong while reading. It
**cannot say "this disk is healthy"**: damage in a file's data shows only when that file is read (checksum
error). So the word on the screen is not "clean" alone.

| Shown | When | Source |
|---|---|---|
| **No damage recorded** · "The app does not check the whole disk." | none of the rows below | |
| **This stick was not removed safely** (the owner's words, 2026-12-24), a note beside any other row, not an error | `initialized` is set and `clean` is not | `SbFlags0.clean` (`bcachefs-tools/fs/format.rs`; a hint, says its comment) |
| **A check is due** · "Run a check on a Linux computer." | recovery passes are requested | ext section, `recovery_passes_required`. Can also follow a version change, so it is not called damage |
| **Damage recorded** | `has_errors`, `has_topology_errors`, or trees with lost data | `SbFlags0`; ext section, `btrees_lost_data` |
| **Damage found while reading** | the engine met an inconsistency in the metadata since the plug-in, also when every call succeeded, or the app refused a file, a folder or the open as damaged (gap G38) | `api::damage`: the engine's error counts, which start at none at the open, the btrees it marked lost since, and `Fs.flags` (`error`, `topology_error`, `errors_not_fixed`), all together |
| **Cannot be opened** and the reason | the superblock is readable, the open fails | the error of `open_engine` |
| **Locked (encrypted)** beside any of the above | needs a passphrase | as today; state from the superblock only |

- **Read before the open.** The open itself edits these fields in memory (`prep_for_start` in
  `fs/sb/version.rs` adds passes), so `read_super` in `tools/fs-read/src/lib.rs` takes them from the disk's
  copy. All of them could be read from our own crate in the experiment: **no engine patch**.
- **Not used as "damaged":** the superblock's error counts (`errors_v2`). They say how often an error ever
  happened and, by their description, are a history. They may be shown as a detail. What counts is
  their growth since the open.
- **A cable fault is not damage.** Today a failed read reaches the app as text and kind `Io` (G20). The step
  keeps the engine's error in `tools/fs-read/src/read.rs`, so a checksum error and a lost stick differ.
- **The open option `errors`** is set to `fix_safe` (2026-12-24, gap [G39](../gaps.md)), so every disk is read under the same one.
- **Due passes do not run at the open** (corrected 2026-12-24): since plan-damage D1 the volume opens with
  `norecovery`. That a check is due is read from the superblock. The snapshot says "Opening ..." while an open runs; today's
  screen cannot show it, as Java asks for the text on the thread that opens.
- **Built in S1** (2026-12-24): `Super` in `tools/fs-read`, `tools/app/rust/src/state.rs` (`DiskState`, `Snapshot`), `api::snapshot`.
  A state the table did not have: **Something could not be read**, for a failed read of the device, never called damage.
  If several are true: damage found, damage recorded, something unread, a check due, no damage recorded.
- Contract: none changed; the provider's rows stay as they are.

### 4.2 Naming what else is on the stick

**Built in S2** (2026-12-24), as detection only: `tools/app/rust/src/foreign.rs`, called when no bcachefs
superblock can be read. It reads the first 8 KiB, and if they are not bcachefs's 512 bytes at 64 KiB, through the block
source and compares fixed marks; no number from the disk is used as a place to read. A failed read is told as that, never as "not known".
A disk whose superblock or layout has bcachefs's mark (at 4120 and 3584) keeps the engine's error, with one exception: the
superblock's mark is gone and the first sector has a partition table. Making a bcachefs empties that sector, so the table is
newer; it is named, and that a mark of an earlier bcachefs is still there. If both marks are lost, the disk is called by whatever
other marks it has, or "not known", though a copy of the superblock may exist further on: it is not looked for.

| Found | The marks (bytes from the start; numbers little-endian unless said) | Written down in |
|---|---|---|
| NTFS | `NTFS` and four spaces at 3; 512 to 4096 bytes a sector at 11 | Linux `fs/ntfs3/super.c` (55 AA is not required there); util-linux `ntfs.c` |
| exFAT | `EXFAT` and three spaces at 3; 53 zero bytes at 11; 55 AA at 510 | Linux `fs/exfat/exfat_raw.h`; util-linux `exfat.c` |
| FAT12, FAT16, FAT32 | plausible sector and cluster size, reserved sectors, number of tables and medium at 11, 13, 14, 16 and 21; and its name at 54 or 82, or 55 AA at 510 without the name of JFS or HPFS at 54 | util-linux `vfat.c` |
| BitLocker | `-FVE-FS-` at 3; or `MSWIN4.1` at 3 and one of its two identifiers at 424 | util-linux `bitlocker.c`; libbde, *BitLocker Drive Encryption (BDE) format* |
| LUKS | `LUKS` BA BE at 0, version 1 or 2 at 6 (big-endian) | util-linux `luks.c`; cryptsetup `lib/luks2/luks2.h` |
| XFS | `XFSB` at 0 | Linux `fs/xfs/libxfs/xfs_format.h` |
| APFS | `NXSB` at 32, blocks of 4096 to 65536 bytes at 36 | util-linux `apfs.c`; linux-apfs-rw `apfs_raw.h` |
| HFS+ | `H+` or `HX` at 1024, version 4 or 5 at 1026 (big-endian) | Linux `fs/hfsplus/hfsplus_raw.h` |
| ext2, ext3, ext4 | 53 EF at 1080; plausible block size, blocks and inodes a group at 1048, 1056 and 1064 | Linux `fs/ext4/ext4.h` |
| F2FS | 10 20 F5 F2 at 1024 | Linux `include/linux/f2fs_fs.h`, `include/uapi/linux/magic.h` |
| btrfs | `_BHRfS_M` at 64 KiB + 64 | Linux `include/uapi/linux/btrfs_tree.h`, `fs/btrfs/fs.h` |
| MBR | 55 AA at 510; the first byte of all four entries (at 446, 16 bytes each) 0 or 80; one entry with a type, a length and a start on the disk | Linux `block/partitions/msdos.c`; util-linux `dos.c` |
| GPT | such an MBR with an entry of type EE; `EFI PART` at 512 or 4096 | Linux `block/partitions/efi.c`, `efi.h`; util-linux `gpt.c` |

Read there: Linux v6.16, util-linux v2.41 (`libblkid/src/superblocks/` and `partitions/`), cryptsetup v2.7.5.

**If several match:**

1. A GPT with its header wins over whatever the first sector names: a partitioning program may keep the first 440
   bytes of what was there. A header without the EE entry in the MBR is a leftover and not named.
2. BitLocker before FAT, then NTFS, exFAT, FAT: at most one of them. Their 55 AA alone is no partition table; the
   entries decide. In such a boot sector an entry from sector 0 on, as `mkfs.fat --mbr` writes, is none; elsewhere it
   counts, as `isohybrid` writes it for installer images. BitLocker To Go has its own numbers where the entries are, so beside
   it only a GPT with its header counts.
3. A partition table wins over LUKS, XFS and APFS, which write the whole first sector when they are made.
4. Where the bytes do not tell (a FAT, exFAT or NTFS boot sector with a real table in it; marks at 1024 or 64 KiB beside
   something in the first sector), all are named, and that some may be left from an earlier use.

Everything else, an encrypted disk without a mark among it, is "not known to this app". No text speaks of damage or of formatting.
**Not built:** looking into partitions, which the first version of this plan had here. Tables are named, not followed (G27).

Before S2 the user saw `invalid_sb_layout at sb/io.rs:477` for such a stick, with the kind `Io`. It is `Unsupported` now, as
[jni-boundary](../contracts/jni-boundary.md) has it for a device this version does not read; Java gets the same exception as
before. No contract changes.

### 4.3 Exporting the log and the errors

- **Kept:** the newest lines, in memory, up to a fixed size, taken where all lines already pass
  (`tools/android-glue/src/log.rs`: our own and the engine's stderr, G22), with the time. Gone when the
  process ends. The cost: after a crash of the app there is nothing to export (Q4).
- **The report:** app version, Android version and model, each volume's state, the last failure, the log.
- **Two forms** (S3, 2026-12-24): the default one leaves out the engine's messages, as they can hold names of files and small pieces of
  what is in them, and says how many; the full one has them, with a warning. Which one the screen offers is decided in S4 to S6.
- **How:** Android's share sheet with the report as text; the user chooses mail, a notes app and so on. The
  text is cut to a fixed size, as Android limits what an intent carries.
- **Why not "save as":** the system's save dialog lets the user pick any place, also another plugged-in
  stick. Our app would then write to a disk the user plugged in, against AGENTS.md rule 1.1. The share
  sheet writes nothing itself.
- **Private data it can hold:** file and folder names (the engine prints a path with a read error: seen in
  the experiment; lookups name the entry), the filesystem's label and UUID, the stick's vendor, product and
  revision (`tools/block-source/src/usb/disk.rs`), Android's device path, sizes. **Not** in it: passphrases (the app takes none) and, in the default
  form, names and contents of files. No code of ours logs the USB serial number. Names cannot be
  removed reliably from the engine's free text, so the app shows the report first, with one sentence
  saying what it may contain.
- Contract: jni-boundary gets the report text (Q2).

### 4.4 The settings gear

At the top right; a second egui screen with a back arrow. At first:

1. **Appearance:** as the system, light, dark. The only stored setting; Rust keeps it in a small file in
   the app's own directory.
2. **Log:** show, share, clear.
3. **About:** version, the engine's commit, licence GPL-2.0, "This app only reads", the list of the parts'
   licences.

### 4.5 Opening the volume in the file browser

A button on each open volume sends Android's `ACTION_VIEW` with the root's address
(`DocumentsContract.buildRootUri`, type `vnd.android.document/root`) to the system's Files app, which is the
same program as the file picker.

- **Checked in Android's source:** the Files app (DocumentsUI) declares this type in the release branches of
  Android 10, 11, 12, 13, 14, 15 and 16; in 10 and 16 the code that opens the root was read too.
- **Not measured:** any real device, the owner's tablet included. S7 measures the tablet.
- **Other file apps** (Total Commander, vendors' own) do not declare it as far as we know; not checked. They
  reach the volume the way they do today, by asking for a folder.
- **If no app answers** (Android throws `ActivityNotFoundException`), the app says: "Open the Files app and
  choose NAME in its side menu." The folder picker is not used as a fallback: it asks the user to grant a
  folder, which has no meaning here.
- The button is absent for a locked, unreadable or unplugged volume. While another app has the volume in
  front, Android may end our process and the root with it (G29): unchanged by this plan (Q6).
- Contract: documents-provider unchanged; the action is in the new boundary calls (Q2).

## 5. Steps

One session each, in order, small commits, documents with the code. Every step ends with `scripts/ci.sh`
exit 0 and, for Rust, the tests of `tools/` (they need
`RUSTC_BOOTSTRAP=$ENGINE_RUSTC_BOOTSTRAP` from `scripts/lib.sh`: `cargo test --locked --workspace`). S1 to S3 improve today's text screen
and need no egui.

| # | Builds | Checked | Gate beside those |
|---|---|---|---|
| S1, **done 2026-12-24** but for the open option `errors` (G39) | the states of 4.1 in `fs-read` and the registry; the snapshot; the engine's error kept in reads; states in today's text | host: a table test of every state, the smoke image, one with a due pass (`bcachefs recovery-pass --set` on the image file), one with damaged data. How to make an unclean image is not known yet; the table test covers the state | `scripts/host-smoke.sh`, extended |
| S2, **done 2026-12-24** | naming other file systems, encryption, MBR and GPT (4.2) | host: boot sectors and tables built in the test, hostile ones among them | `scripts/host-smoke.sh`, extended |
| S3, **written 2026-12-24** | the log kept in memory, the report text (4.3): `tools/android-glue/src/kept.rs`, `tools/app/rust/src/report.rs`, `api::report` | host: size limit, cut lines, dropped lines counted, hostile text, threads, a stopped engine, no engine message in the default form, the report of a damaged image | `scripts/host-smoke.sh`, extended |
| S4 | egui 0.38.1 in the lock with our stand-in (decision of 2026-12-22, in place of 0.34.3), the stricter licence checks (section 2), both screens in Rust: `tools/ui`, `tools/app/rust/src/screen.rs`. **Done 2026-12-25**, on the host only | host, without a graphics chip: every state drawn, every button pressed at its place, at two sizes and large text | `scripts/licences.sh` (made to fail on Apache-only); hosted `cargo deny` |
| S5, **written 2026-12-25**, not compiled when this was written | the contract text (Q2), `UiView`, the boundary calls, the renderer (`tools/app/rust/src/view.rs`), the fallback; Back, insets, dark mode, rotation | build only: exports, `libEGL.so`, Android lint | `scripts/android-build.sh`, extended |
| S6, **written 2026-12-25**, not compiled when this was written | the actions: open in Files, share, settings file (`tools/app/rust/src/settings.rs`); the checkbox and the warning for unverified files ([decision](decisions.md), 2026-12-24), which comes on our screen after a refused open; the report on a page before it is shared ([decision](decisions.md), 2026-12-25). The notification comes with [plan-damage](plan-damage.md) D5 and D9 | host: which action a press gives, the settings file, the shared report's size, each refusal's warning; a report shared as it was read; build | `scripts/android-build.sh` |
| S7, **script written 2026-12-25**, not run on the tablet | `scripts/ui-smoke.sh`, new, using the debug image root (E11). The debug build logs the screen's state and where each button is; the script taps there | **tablet, no stick**: the app stays alive, the state is the image's, the gear opens, the share sheet appears, Files opens on the volume; also dark mode, large text, rotation, the screen off and on, slow and moving taps, the option over a new start, the warning on a damaged copy of the smoke image; frames and processor time at rest are printed | `scripts/ui-smoke.sh` |
| S8 | the run with the stick; ROADMAP and works; then a review as after goal 5 | **owner present**: state of the real stick, an exFAT stick named (read only), rotation, dark mode, large text, unplug while the app shows | `scripts/usb-provider-smoke.sh --phase both`, then the owner's checklist printed by `scripts/ui-smoke.sh --phase stick` |

The run with the owner's stick already decided for before the GUI code (decisions, 2026-12-22) comes before
S4; S1 to S3 change only today's text screen, and the manager may place it earlier.

**Gate per ROADMAP item**

| Item | Host | Tablet, no stick | Owner |
|---|---|---|---|
| Status | `host-smoke.sh` (S1) | `ui-smoke.sh` | the stick's state |
| NTFS, exFAT, partition table | `host-smoke.sh` (S2) | | a foreign stick, if the owner has one |
| Log and errors | `host-smoke.sh` (S3) | `ui-smoke.sh` | reads one report |
| Settings gear | tests of S4 | `ui-smoke.sh` | |
| Open in the file browser | tests of S6 | `ui-smoke.sh` | opens a file from there |

An exFAT stick for S8 would be a second device, so it needs its own owner decision naming it (E12 names one).

## 6. Risks, and what is out of scope

**Risks**
- egui 0.34.3 is not the newest and gets no promise of fixes. `cargo audit` (hosted) watches it; the way to
  a newer one is in section 2.
- Never run on the tablet: egui's drawing, touch, the font, the time per frame. S5 only builds; S7 is the
  first real proof. If the graphics driver refuses, the plain text remains.
- A state that says too much. The wording of 4.1 is the guard, and its table test.
- The open of a large disk may outlast the 600 s wait (not measured); due passes no longer add to it (`norecovery`).
- The log of a healthy open can contain "going read-write" (seen with a due pass). It is the engine's
  in-memory state; the block source refuses writes. The report explains it in one line.
- The Java grows by a view with real behaviour; the rule "no logic in Java" must hold in review.

**Out of scope:** reading partitions (G27) or other filesystems; repairing or checking a disk; entering a
passphrase (it needs text entry, which a self-drawn view does not get for free; locked volumes stay locked);
browsing files inside our app; a background service (G29); 32-bit devices; translations; store release;
a new icon.

## 7. What was tried for this plan

On 2026-12-22, in a throwaway copy of `tools/` below `/var/tmp/abfs/goal6-try`, since removed; Rust 1.100.0,
the repository's workspace unchanged, no device.

- egui, egui_glow 0.34.3 and glow 0.17 resolve beside the engine; with `kurbo` 0.13.1 no version differs
  from the engine's lock (`tools-sync.sh` on the copy named only the copy's different paths).
- Host test: a frame with a label and a button drawn without a graphics chip, with a font file loaded at run
  time and none bundled; a simulated press on the button was seen.
- Android: a library with egui, the OpenGL painter and `abfs-app` links for `aarch64-linux-android`.
- The superblock fields of 4.1 read from our own crate on copies of the smoke image: untouched, with a pass
  requested, and with damaged data; the last has the clean mark, which is about the shutdown.
- Read, not run: crates.io (versions, licences, required Rust), the crates' sources, Android's source for
  DocumentsUI, `GLSurfaceView` and fonts, Android 16's behaviour changes, the FSF's licence list.

**Not verified:** anything on a device; `cargo deny` with the new list; the complete licence tree of
`accesskit_android`; how vendors' file apps answer `ACTION_VIEW`; whether every device has Roboto.

## 8. Questions for the owner

Understandable without the rest. The recommendation is the first option each time.

1. **Which egui version?** egui is the library that draws the screen. The newest versions contain a small part
   whose licence (Apache-2.0 only) does not go together with our GPL-2.0 engine.
   (a) Version 0.34.3 from May 2026: all licences fit. (b) The newest version, with that small part
   replaced by our own code, and a larger change to the engine's version list.
   **Recommended: a.** It does all we need with less to maintain; (b) stays possible later. Either way the
   automatic licence check is made stricter, as today it would not notice such a part.
2. **May the rules between Java and Rust grow, and the Java with them?** The screen needs one new Java file
   (the drawing surface) and additions to two, and about six new calls into Rust; Rust still never
   calls Java. Also: if only the drawing code crashes, other apps can go on reading the stick.
   (a) Yes, as in section 3. (b) Yes, but a drawing crash stops everything, as the rule says today.
   (c) No: stay with the plain text screen.
   **Recommended: a.** Android gives touches and a drawing surface only to Java, and no Java library is added.
3. **What may the app say about a disk's state?** It cannot promise that a disk is healthy, because it does
   not check all of it.
   (a) "No damage recorded", "Not unplugged cleanly", "A check is due", "Damage recorded" or "found",
   "Cannot be opened". (b) Only "clean" or "damaged".
   **Recommended: a.** The disk's clean mark is about the shutdown, not the files; "clean" on our screen would promise more than we know.
4. **How is the log kept and given out?** It can contain file names, the disk's name and the stick's model.
   (a) Kept in memory only, shown first, then passed on through Android's share menu. (b) The same, but also
   kept in a file inside the app, so that it survives a crash. (c) Saved as a file wherever the user picks.
   **Recommended: a.** It leaves nothing behind. (c) could write to another plugged-in stick, which our
   read-only rule forbids.
5. **Should the app also name what is on a stick it cannot read?** It is small: about recognising marks,
   not reading files.
   (a) Yes: NTFS, exFAT and partition tables, also what is inside the partitions, and FAT32, as many
   sticks have it. (b) The same without FAT32. (c) Later, as its own item.
   **Recommended: a.** Most bought sticks have a partition table; without a look inside, the app would
   say little.
6. **Should the disk stay available when our app is in the background?** Android may end our app when it needs
   memory; the disk then disappears from the other app until ours is opened again.
   (a) Leave it as it is for goal 6 and note when it happens. (b) A permanent notification that keeps the app
   running.
   **Recommended: a.** Nobody has seen the problem yet, and (b) needs more Java.
7. **How much for blind users in the first version?** Our screen is a picture to Android's screen reader.
   (a) The screen reader reads the state aloud, but cannot press the buttons; written down as a gap. (b) Full
   support now, with another library and embedded Java code.
   **Recommended: a**, as long as the app is not published; (b) before it is.
8. **What is in the settings at first?** (a) Light or dark appearance, the log, and "About" with the licences.
   (b) Only the log and "About".
   **Recommended: a.** It is one small stored choice and makes the gear worth having.
9. **A folder with one damaged entry (G35):** today the whole folder does not open.
   (a) Leave it for goal 6; decide when a test image with such damage exists. (b) Show the readable entries and
   say in our app that some are missing.
   **Recommended: a.** The other app would not know that something is missing, and we cannot test it yet.
