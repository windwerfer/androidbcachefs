# Plan: telling the user about damage, and rescue

> **Status:** plan, D1 built; revised the same day for the strict rule, section 0 wins over the rest · **Written:** 2026-12-23 ·
> **Pin:** `66f0d49` with patches 0001 to 0019 · **Gaps:** G14, G20, G29, G35, G38 ([gaps](../gaps.md)) ·
> **Contracts:** [documents-provider](../contracts/documents-provider.md),
> [jni-boundary](../contracts/jni-boundary.md), [block-source](../contracts/block-source.md)

The app knows that the engine met damage on an open volume (G38) but shows nobody. This plan brings it to the user under
the owner's rules R1 to R8 ([decisions](decisions.md), 2026-12-23). Marks: **tried** (on images, on this computer),
**read** (in the code only), **tablet** (needs a check there). Engine paths are below `bcachefs-tools/fs/`.

**In short**
1. Open without the engine's repair passes, and compare each file's extents with the sector count in its inode before the
   first byte leaves. No patch. In the test it caught 380 of 397 wrong files. The rest get only the disk-wide warning.
2. Wrong file data already gives an error today. Neither rescue mode needs a patch.
3. Rescued files live in an entry of their own beside the stick, as `NAME.incomplete`. The normal entry never changes.
4. R1 and R3 cannot be met in full while another app copies. Section 1 says where.

## 0. Revised: the strict rule (owner, 2026-12-23)

A file also counts as damaged when a btree node on the way to it failed its checksum and has no good copy, even if the
file looks whole ([decision](decisions.md)). The logs of section 10, counted again for this (2026-12-23, `probe2.log`; node =
the node over the file's inode or extents is marked `need_rewrite_error`):

| Opened with | Wrong files | Node | Sector sum | Both together | Good files held back by "both" |
|---|---|---|---|---|---|
| `recovery_passes_skip_scheduled`, three images | 397 | 29 | 380 | 394 | 41,364 of 367,452 |
| `norecovery`, two images (smoke, sparse) | 388 | **386** | 372 | 386 | 38,753 of 57,106 |

- **The choice in section 2 changes: `norecovery`**, as winbcachefs does. The marks on the nodes mostly do not survive the other
  option; why is not looked into. Undamaged images gave no error with it either, the unclean one included (`sum.log`).
- The 2 files missed with `norecovery` came from damaged *dirents* nodes, which the probe did not ask for files. The strict
  rule asks: the entry in the folder, the inode, the extents. Not tried yet.
- **Folders:** the marks also name most wrong folders (58 of 67, with 1,927 of 2,993 good ones). So a folder's warning and
  the list can name folders instead of the whole disk. A lost whole node of names stays invisible in the folder.
- Two more checks of winbcachefs: an extent that ends past the file's size, rounded up to a block, is damage; equal sums
  alone never prove a file whole (a flipped `unwritten` bit, an older extent showing through after a snapshot).
- **The price is high on a small stick**, where one node holds every file: one flipped bit can hold back all of them. The
  owner accepts it; rescue gives them. Rescue must therefore reach every file held back, not only those with a gap.
- **Texts:** "5 damaged files skipped", no vague warning about the copied files. Our count says "so far": we see no end of a copy.
- **The rescue entry** (owner, 2026-12-23, [decision](decisions.md)): holds only the damaged files, or all with a tick box; how to
  rescue is one choice of three, previous version (default), zeroes, ignore checksums, each with the number of files it gives
  back. This replaces the two switches of D8 and D10. D8 builds the entry with zeroes, then ignore checksums (D7); the previous
  version is a step of its own, after a trial of `journal_rewind`. The entry's document ids name the choice, so that an id
  handed out before a change never delivers another kind of rescue.
- **Two kinds, counted apart from the start** (owner, 2026-12-23): *damaged* (own data fails, or something is known to be missing:
  the sector sum, an extent past the size, a failed read) and *cannot be verified* (only a node on the way is marked). D2
  returns the kind, D4 counts both, D8 names them `photo.jpg.incomplete` and `photo.unverified.jpg`. The choice of three is
  for damaged files only.
- **All as one zip** (owner, 2026-12-23): after the list of D10, a step of its own. Saved where the user chooses, with the folders of the
  disk and a text file of what is missing. Open: zips above 4 GB or with more than 65,535 files need the format's 64-bit form;
  own code or a crate (licence, section 5 of AGENTS.md); lines of code.
- **`norecovery` also avoids three endless opens** (2026-12-23, E12 to E14 of the shared list; tried on this engine): a damaged freespace
  node, an accounting node that cannot be read, and a journal bucket that cannot be read. In the last case the open ends but
  the root folder can differ, with `journal_entries_missing` as the only sign: D1 makes that sign an error the user sees.
  `recovery_passes_skip_scheduled` avoids only the second.
- **E9 stays with either option** (a panic or an endless walk after one flipped bit). winbcachefs' `patches/0013` ends it, reviewed there:
  D1 takes it over as our next engine patch. The probe's panic at `btree/iter.rs:694` is E9.
- **An open needs a time limit** as a last resort: one engine thread serves all sticks, so an endless open blocks the app. A step of
  its own after D1.
- **For D1, reported by winbcachefs, not tried here:** a half-written newest journal entry makes the engine drop older ones too, and
  a stick that was only pulled out looks damaged (46 of 60 of its unclean images). With the option `read_entire_journal` all 46 opened
  without that. D1 tries it, and checks that the files are then right.
- **Not removed safely** (owner, 2026-12-23): a step with the first screen of goal 6. To find out: which sign the disk gives, and
  whether the journal's newest entry holds a time on every disk.
- **The list on the screen** (owner, 2026-12-23): name left, date of the previous version right, view and download for each file.
  Part of D10; a download is our own copy, so R2, R3 and R6 hold in full there.
- **Check this disk** (owner, 2026-12-23): a step of its own after D4; it fills the list and gives the three numbers.
- **To solve first:** walking nodes made the engine panic at `btree/iter.rs:694` (section 2). The check must look at the
  nodes on the path to a key without that walk, or the panic must be fixed.

## 1. The rules on Android

| Rule | How the user reaches it | Verdict |
|---|---|---|
| R1 damage never looks like success | Opening or reading a file known to be damaged fails; a folder opens with an error line; the root's summary and our notification say "damaged" | **Cannot in full.** (a) Some damaged files cannot be told from good ones (section 2). (b) Android's file manager copies a folder with missing entries without a word (section 5). (c) Data stored without checksums. Nearest: the disk-wide warning for (a) and (b); nothing for (c) |
| R2 a damaged file is not copied, not even its beginning | Lost extents: the open fails, no byte leaves. Wrong checksum: the read fails when it gets there | **Cannot promise for the second.** The bytes before it are already with the other app. AOSP's file manager deletes its unfinished copy (read; tablet); other apps are not known |
| R3 at the end the user learns what is missing | A list in the app and a count in the notification, while reading goes on | **Cannot in full:** we see no end of a copy, and no file that nobody tried (section 6). Nearest: our list, and a check of the whole disk (question 1) |
| R4 rescue on request | A switch in the settings; then an entry "Rescue" beside the stick | Can. Gaps are zeroes in place. The missing amount is known for a file once it was read to its end |
| R5 ignoring checksums is separate | A second switch, usable only while rescue is on, with its own warning | Can |
| R6 `NAME.incomplete` | The name in the "Rescue" entry | Can for the name we give; an app may save under any name it likes |
| R7 nothing overwritten or repaired | Always | Can for the stick. What a file manager does at the target is not ours |
| R8 the same words | Texts of the app: damaged, incomplete, rescue, ignore checksums; the help names `ddrescue` | Can |

## 2. Which file is hit?

All calls of the app run one after another on one engine thread, so readers do not disturb each other. But the engine
reads many nodes at the open, keeps them, and works in the background: the call that meets damage is mostly not the call
that gives the wrong answer.

**Tried** (host, 2026-12-23): one bit flipped in a leaf of the dirents, inodes or extents btree, 396 cases on three images
made by format (smoke, sparse files, many files), every folder and file compared with the undamaged image.
"Caught" is wrong answers found; "false" is right answers called damaged.

| Way to tell | Files caught | Files false | Folders caught | Folders false |
|---|---|---|---|---|
| **As the app opens today:** 979 wrong files, 126 wrong folders | | | | |
| The damage counter moved during the call | 0 | 6 | 11 | 13 |
| A btree node over the file's keys was read with an error | 29 | 41,364 | 34 | 1,627 |
| Extents differ from the inode's sector count | 671 | 8 | does not apply | |
| The engine's own damage record for the inode | 575 | 430 | 7 | 13 |
| **Without the repair passes:** 397 wrong files, 74 wrong folders | | | | |
| The damage counter moved during the call | 0 | 6 | 11 | 13 |
| A btree node over the file's keys was read with an error | 29 | 41,364 | 34 | 1,627 |
| **Extents differ from the inode's sector count** | **380** | **4** | does not apply | |

- **Counter:** useless for files. The nodes were read before.
- **Asking for the lost range:** `note_lost_extents` (`init/damage.rs:301`) knows ranges only of whole lost extents nodes,
  and they are private to the engine. For single dropped keys the key itself is garbage, so only the node's range is
  left. On a small stick one node holds every file. A walk over nodes also made the engine panic in two
  earlier cases on damaged interior nodes (`btree/iter.rs:694`); only the probe walks so, not the app.
- **Sector count:** the engine's own check does the same sum (`posix/check_extents.rs:84-102`). Holes of real sparse files
  are in neither number: none of the false alarms came from one. The false ones had a damaged inode. On nine undamaged
  images (11,535 files; sparse, compressed, encrypted, unclean, links) there was no false alarm. Images
  written by Linux were not checked. For up to 213 extents it took 18 to 96 microseconds with cached nodes; large files:
  not measured. An inode marked `i_sectors_dirty` cannot be judged.
- **A patch** could note the range of each node that lost keys. It would still name whole nodes. Not worth a patch.

**The repair passes hide damage.** When the open meets a damaged node, the engine runs its check passes in memory and
sets the sector count to what is left, so a file with a lost part looks whole and reads as zeroes. The option
`recovery_passes_skip_scheduled` (`opts.rs:492`, `init/passes.rs:730`) leaves them out. **Tried:** wrong files fell from
979 to 397, files that fail with an error rose from 8 to 1,693, and of 35 disks that had not opened 29 did.
`norecovery` gave the same file results on the two images tried but changes more, so it is not needed. What the option does to a disk of an older
format version, whose upgrade passes are then skipped, is **not tried**: step D1 must.

**Recommended:** skip the passes; at each open of a file compare the sums; on a difference fail with "damaged".

**What is missed:** 17 of 397: a key used although its checksum was wrong and its contents changed, or damage in the inode
itself or its name (size, a missing file). In every case where the disk opened, it was known to be damaged. There the file reads normally and the
user sees the disk-wide warning: *"This disk is damaged. Some files or folders may be missing or wrong."* We never say
that a file or disk is in order.

**Folders:** no way tells which one lost entries. The number of subfolders in the inode (`posix/check_dirents.rs:78`)
would show a lost folder, not a lost file (read, not tried). So every folder of a disk with damaged metadata carries the warning.

## 3. File data with a wrong checksum

**Tried**, one bit flipped in one extent:

| Data | Today | Beside the error |
|---|---|---|
| Plain, crc32c | Error; no wrong bytes with success. The whole extent is lost (64 KiB: 17 blocks of 4 KiB) | One byte differs |
| Encrypted (key in the clear) | The same | One byte differs |
| Compressed (zstd) | Error, 33 blocks | Whole extent read: 314 bytes differ, 2 missing. Partial reads deliver nothing |
| Marked as poisoned by an earlier writer | Error at once (`data/read.rs:1236`) | Nothing, or one byte differs with `no_poison_check` |
| Written with `data_checksum=none` | **Wrong byte, success, no sign** | |

The engine retries, copies what it has and then returns the error (`data/read.rs:1652-1770`). A read goes on over
the other extents after one failed.

**Rescue (R4), no patch.** On a checksum, decompression or medium error the range is read again block by block, and a
block that fails becomes zeroes; the zeroed bytes are counted. For a file whose sums differ the lost parts already read as zeroes at their
place; the missing amount is the difference of the sums, the place is unknown. **A pulled stick must stay an error**, never
zeroes: the read keeps the engine's error (today it becomes text, `tools/fs-read/src/read.rs`) and the volume's state is asked first.

**Ignoring checksums (R5), no patch, with care.** Pass `no_poison_check` (public, `data/extents.rs:119-129`), read whole
extents, and take the bytes that came with a checksum error. The buffer must be zeroed first: it is shared, so bytes
of another file would otherwise come out. All other errors stay gaps. **Open:** small files kept inside the btree deliver nothing on a
wrong checksum (`data/read.rs:964-985`). Either we copy the bytes from the key ourselves (`data/inline_data.rs` is public;
not tried) or they stay gaps. No patch for this.

## 4. The name `NAME.incomplete` (R6)

| Way | Result |
|---|---|
| Name chosen at the open | **Does not work.** The file manager creates the target with the listed name before it opens the source (AOSP `CopyJob.java`, read) |
| Changed names in the normal folders | Lost extents could be known when listing, at the cost of one sum per file. A wrong data checksum is known only after the file was read. An app that listed earlier keeps the old name, and would get rescued data under it |
| Everything renamed under a rescue entry | Never a wrong name, but whole files are called incomplete too, and all is copied again |
| **Recommended: a rescue entry with only the damaged files** | "Rescue: *stick*" shows, in their folders, the files on our list (section 6), as `NAME.incomplete`, with document ids of their own |

- The normal ids **always** fail on damage, rescue on or off. So an app that still holds an old name or an open file gets an
  error, never zeroes.
- A file that turns out damaged in the middle of a copy from the normal entry fails there, joins the list, and appears in
  the rescue entry. In the rescue entry further gaps are no surprise: the name already says it.
- The user works in two steps: copy, then turn rescue on and copy the rescue entry. A damaged file nobody tried is not in
  it, unless its folder was listed there and the sums differ, or the disk was checked (question 1).
- The type must be `application/octet-stream`: with `image/jpeg` Android would save `a.jpg.incomplete.jpg` (AOSP
  `FileUtils.java:1284`, read). A name too long for the added ending must be shortened before it.
- Both switches end when the stick is unplugged, and the rescue entry goes with them.

## 5. What reaches the user in the file manager

Read in AOSP (android16-release). Lenovo's own app and others: **tablet**.

| Means | What it does | What it cannot |
|---|---|---|
| Root summary | Shown under the stick's name in the side menu (`RootItem.java:170`) | Not seen inside a folder |
| `EXTRA_ERROR` on a listing | A line with a warning sign above the entries (`Message.java:174`) | Ignored while copying |
| `EXTRA_INFO` | The same without the sign; not shown beside an error | Too weak for R1 |
| Error at the open | The copy skips this file, goes on, and reports at the end (`CopyJob.java:270-300`) | Our reason is probably not shown (tablet) |
| Error in a read | `EIO` through the proxy descriptor (`FuseAppLoop.java:284`); the unfinished copy is deleted (`CopyJob.java:729`) | A player may show the beginning and stop; what each app does is its own |
| A listing that throws | A general error text, and the folder's copy fails | Against the owner's decision that a damaged folder opens |

- Metadata damage: `EXTRA_ERROR` on every folder of the disk. Damage only in file data: the summary and the list, folders without a line.
- **A folder copied from a damaged disk may miss entries and the copy reports success** (`CopyJob.java:829-864` looks only at
  `EXTRA_LOADING`). Only our notification can say so.
- A bad entry inside a listing (G35) is left out and the line is shown, instead of failing the whole folder.

## 6. Our own list, and damage found late (R3)

For each volume the app keeps a list until the process ends: path, what happened, bytes missing. Order: first what was
lost (folders with left-out entries, rescued files with gaps), then what was only skipped (damaged files not copied).

| Case | In the list? |
|---|---|
| Open refused, or a read failed, even halfway | Yes, as "not completely read" |
| Rescued, read to its end | Yes, with the bytes missing |
| Rescued, closed before its end | Yes, "at least" so many bytes |
| Damaged, never tried by the other app | **No**, unless the disk was checked |
| Entries missing from a folder | Only "folders may miss entries", no names |
| Copied, but its damage cannot be told | **No**; only the disk-wide warning |

We cannot tell a copy from a preview, nor say "finished": the text is *"3 damaged files so far"*. The app that asked can be
recorded, but not what it did with the answer.

- **Found late:** the state only grows. The change is announced for the roots and for the open folders (today only the roots
  have a notification address; the listing needs one too), so the line appears in an open window (tablet). A file already
  copied cannot be called back: the notification says *"Damage was found after files had been copied. Check the copies."*
- **Found at the close:** the engine's log is looked at once more after the close. The close error alone proves nothing: undamaged
  compressed images give one too. The last state stays in the app and the notification after the unplug.
- **Process killed** (G29): list and state are lost. The service behind the notification makes that less likely (not measured).

## 7. Contract changes needed (not made here)

- **documents-provider:** the warning on listings and in the summary; a damaged file fails at the open; notification for folders;
  the rescue entry, its ids, names and type; bad entries left out (G35).
- **jni-boundary:** a listing carries a message; calls to set the two switches and to read the list; both end at the close.
- **block-source:** `recovery_passes_skip_scheduled` among the open options, with the reason.
- **test-images:** images damaged on purpose, made by a script that names each byte it changes.

## 8. Steps

One worker each. Lines are rough estimates, not measured. D1 to D8 need no screen and no tablet.

| Step | Delivers | Test on this computer | Rust / Java |
|---|---|---|---|
| D1, **done 2026-12-23**, see [gaps](../gaps.md) G38 for journals over 64 MiB | Open with `norecovery` (section 0). First, also against the other option: unclean, old-format and Linux-written images, before and after | Walks of all test images give the same answers; the damaged cases above | 20 + tests / 0 |
| D2, **built 2026-12-23**, its review's findings fixed, see [devlog](devlog.md) | Strict: the nodes over a file's folder entry, inode and extents, then the sector sums and an extent past the size; error "damaged" (R1, R2) | Flipped bits: wrong files fail; sparse, linked, compressed and shared-extent files do not; time on a large file | 120 / 0 |
| D3 | Errors keep their kind: checksum, medium, stick gone. Shared with step S1 of [plan-goal6](plan-goal6.md) | A source that fails on request | 100 / 0 |
| D4 | The list per volume, and the look after the close (R3) | Failed open, failed read, half-read file, damage only at the close | 150 / 0 |
| D5 | Warning on listings and summary, folder notification, bad entries left out | Table contents in Rust tests; the Java part compiles | 120 / 10 |
| D6 | Rescue reads with zeroes and a count (R4) | Each byte outside the gaps equals the original; a pulled source gives an error | 150 / 0 |
| D7 | Ignoring checksums (R5), inline data tried | The table of section 3; no byte of another file in the answer | 100 / 0 |
| D8 | The rescue entry (R6), switches as Rust calls | Normal ids fail with rescue on; names, ids, type; entry gone after the close | 200 / 0 |
| D9 | Notification with the count, and its service. After D4 | Lint and build; the text in Rust tests | 60 / 120 |
| D10 | Switches, question marks, list on the screen. **Needs the screens of goal 6** | Texts and states in Rust tests | 200 / 10 |
| D11 | The tablet: every "tablet" above, with a damaged image, no stick | None; `--phase image` with new checks | 100 / 60 |
| D12 | The option "Open unverified files too" ([decision](decisions.md), 2026-12-23) as a Rust call: unverified files open in the normal entry, damaged and unread ones never; still counted. Its place on the screen comes later | Off: as D2. On: only the unverified ones open; switched while a file is open; off again after a restart or not: to be settled | not estimated |

D2 depends on D1; D12 on D2 and D4; D4 on D2 and D3; D5 on D4; D6 on D3; D7 on D6; D8 on D4 and D6. D11 may check D5 early.

## 9. Questions for the owner

1. *(Answered 2026-12-23: yes, and its result says what the user can do.)* **A "check this disk" button?** It would read every file once and fill the list, so that R3 names also the damaged files
   nobody copied. It takes as long as reading the whole disk. *Recommended: yes, after goal 6.* Without it R3 stays incomplete.
2. *(Answered 2026-12-23: yes, with a choice of three and "show all files", see section 0.)* **Rescue as an entry of its own beside the stick**, holding only damaged files, as a second step after the normal copy?
   *Recommended: yes.* It is the only way found that keeps R6 for files whose damage shows up in the middle.
3. *(Answered by the strict rule: only files that no damaged node leads to.)* **A disk with damaged metadata: may files that look whole still be read?** A few of them may be wrong
   (17 of 367,849 files read in the test). *Recommended: yes, with the disk-wide warning.* Refusing all would
   contradict R2, "all others are copied".
4. *(Settled: it opens with a warning, decision 2026-12-22, and most damaged folders can be named, section 0.)* **A damaged folder opens with a warning, but copying it says nothing about missing entries.** Keep that, or
   refuse the folder? *Recommended: keep*, and let our notification say it.

## 10. What was tried

Copy of commit `e968bed`, host only, images made by format; scripts and logs in `/var/tmp/abfs/plan-damage` (`run.sh`,
`raw.rs`, `tally2.py`, `logs/raw.log`, `probe2.log`, `sum.log`). One foreign image, damaged on purpose, did not finish with the repair
passes: the test ended with a failure after minutes, cause not looked into; without the passes it gave an error at once.
Nothing here ran on the tablet.
