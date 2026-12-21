# Code-quality review, goal 5

Session g5-review (plan-goal5 S10, decision E13), 2026-12-21, at 1d83543 (pin 66f0d49, patches
0001-0009 unchanged since goal 4). Review only: no code, test, script, build or patch was changed.
Measured against [code-quality](../contracts/code-quality.md) (rules 1-13),
[block-source](../contracts/block-source.md), [jni-boundary](../contracts/jni-boundary.md),
[documents-provider](../contracts/documents-provider.md), AGENTS.md, and the owner decisions E1-E13
and 2026-12-20 in [decisions](decisions.md). Read by hand, line by line; nothing was run but
`scripts/docs-check.sh` and `scripts/lint.sh` (both exit 0, 2026-12-21), so every finding comes
from reading, none from a failing run.

In scope (everything goal 5 added or changed since review-goal4's 7c825c6): `tools/block-source`
(`src/usb/`: `bot.rs`, `scsi.rs`, `disk.rs`, `descriptors.rs`, `usbfs.rs`, `mod.rs`; `file.rs`'s
changes), `tools/usb-sim`, `tools/fs-read`, `tools/android-glue`, `tools/app/rust` (`api.rs`,
`error.rs`, `id.rs`, `jni.rs`, `mime.rs`, `registry.rs`, `resolve.rs`, `rows.rs`), the Java and
manifests of `tools/app` (`src/main`, `src/debug`), the USB mode of `tools/android-smoke`, the goal 5
scripts (`usb-smoke.sh`, `usb-provider-smoke.sh`, `sonar-reports.sh`, `android-build.sh`,
`licences.sh`), `.github/` and `sonar-project.properties`. Read for test coverage only: the tests of
these crates, `usb-sim` as test equipment, `host-smoke/src/usb.rs`.

Severity: **must**: a contract rule broken in a way that can do harm; **should**: a rule broken, fix
it; **nit**: small, fix when the area is touched. "Group" names the fix session below. **Owner**
marks a finding whose fix needs an owner decision or a contract change (AGENTS.md section 5).

Counts: **1 must, 5 should, 21 nit** (27). Per area (must/should/nit): app Rust 1/3/8, fs-read
0/1/3, block-source USB 0/1/6, Java 0/0/2, contracts and docs 0/0/1, tests 0/0/1. Three need the
owner: 1, 2 and the alternative of 5.

## Findings: must fix before goal 5

1. **must** · **Owner** · `tools/app/rust/src/registry.rs:323-328` (`index` by UUID alone),
   `:332-343` (`close`), `:420-431` (`read`); `tools/app/src/main/java/org/androidbcachefs/
   ProxyRead.java:26-27`; `id.rs:56-73` · documents-provider *Failure* ("After the disk is
   unplugged, open descriptors fail every further read with an IO error"), jni-boundary
   *Ownership* ("closing a root releases the source; any later call on it or its documents fails").
   A proxy descriptor reads by document id (`UUID:subvol:inum`) and nothing else. After an unplug,
   `close` removes the volume and old reads fail, as the contract says; but when the same stick is
   plugged in again while the process lives, `Registry::open` registers a new volume under the same
   UUID, and every descriptor still held by another app reads again: `on` finds the volume by UUID,
   `file` and `read_at` need no listing for a regular file. If the stick was changed on another
   machine in between, the inode number may now be another file, and the reading app gets another
   file's bytes under the old name with no error. Read-only holds; the wrong data is served. No
   test closes and reopens a volume of the same UUID. Fix (owner picks): (a, recommended) an open
   generation per volume in the document id, e.g. `UUID:GEN:subvol:inum`, with `GEN` a counter of
   the process's opens; an id of an earlier open is `NotFound` (documents-provider *Documents* says
   ids are stable while the filesystem is open, which this keeps; its wording and jni-boundary's
   need a line); (b) `Provider.open` returns a handle that `Provider.read` takes and a new
   `release` call frees in `ProxyRead.onRelease` (jni-boundary change, more Java). Test: the image
   test closes the root, opens the image again, and checks that an id and a read of the first open
   fail and the new ones work. (A) **Fixed** in c23544b (owner: option (b), 2026-12-21): handles
   bound to the volume's open (`Registry::open_document`, `read`, `release`), `Provider.release`
   from `ProxyRead.onRelease`; ids unchanged.

## Findings: should fix

2. **should** · **Owner** · `registry.rs:158-191` (`shown`), `:194-207` (`row`), `:248-258`
   (`children`) · documents-provider *Documents* (a symlink "is shown as what it points to"). Gap
   G33, open: a symlink to a directory is listed with `MIME_TYPE_DIR` under the link's own id, and
   `children` of that id stats the link and answers `NotADirectory`, so the picker shows a folder
   that does not open. G33 already says the fix must decide what `isChildDocument` answers below
   such a link. Options: (a, recommended) the row of a symlink to a directory carries the target
   directory's document id under the link's name (the same document under two names, as for a hard
   link; `isChild` then answers by the target's real parents, so the target's entries are outside
   a tree rooted at the link's directory when the target is elsewhere); (b) `children` and
   `isChild` follow the link, the link's id standing for the target (more code in `Registry`);
   (c) leave symlinks to directories out (a contract change of E7). Test: a symlink to a directory
   in a test tree (the image test, `make-test-image.sh` and its manifest; `usb-provider-smoke.sh`'s
   `provider_view` refuses one today, G33). (B) **Fixed** in 9a559b2, owner Q2 = (a): the row
   carries the target directory's id under the link's name; `make-test-image.sh --kind links`
   (symlinks to directories, chained, to the root; broken, escaping, absolute, loops), which the
   app's image test checks by id and children.
3. **should** · `tools/fs-read/src/lib.rs:171-172, 192` (`Super::encrypted = crypt().is_some()`)
   against `:114` (`key_for` opens a superblock whose key is stored in the clear without a
   passphrase); `registry.rs:299` · rule 1 (one job, one place), rule 5. Two answers to "does this
   filesystem need a key": a filesystem formatted `--encrypted --no_passphrase` (key in the clear,
   which `key_for` and the engine open without a passphrase) is registered locked, "locked:
   encrypted, this version takes no key", and never opened, although it would open. The doc
   comment of `encrypted` ("its open needs a passphrase") states the right rule. Fix: one predicate
   (`crypt` present and `key().is_encrypted()`), used by `read_super` and `key_for`; rename the field
   (`needs_passphrase`) or fix its doc. Test: `read_super`'s answer for the two crypt fields
   `tests.rs` already builds in memory (`crypt_sb(true|false, ...)`), and a registry test or image
   test that a key-in-the-clear volume opens. (C) **Fixed** in c1986f6: `needs_passphrase`, the
   field renamed; `make-test-image.sh --kind encrypted` keeps `clear-key.img`, which the app's
   image test opens unlocked and reads whole.
4. **should** · `registry.rs:111-127` (`VolTree::lookup`), `fs-read/src/lib.rs:394-417`
   (`read_dir`) · rule 1 ("no shortcuts"; a cost nobody weighed), plan-goal5 1.5. Resolving one
   path component reads the whole directory, and `read_dir` itself looks every name up: a lookup
   costs a full listing of `n` entries plus `n` engine lookups. A directory of `n` symlinks to
   siblings (a common shape: `lib*.so -> lib*.so.N`) costs about `n` x `n` lookups on its first
   listing, all on the one engine thread that every other provider call waits behind. Not
   measured on the tablet; the test trees have one symlink. Fix: `Volume::lookup(dir, name)` in
   fs-read (`dirent::lookup`, which `read_dir` already calls), used by `VolTree::lookup`, remembering
   only the entry found. Test: a fs-read image test of `lookup` (found, missing), and the resolve
   tests unchanged. (C) **Fixed** in 9311b3d.
5. **should** · `tools/block-source/src/usb/usbfs.rs:218-228` (the found `configuration` is
   dropped), `descriptors.rs:176-193` (every configuration scanned) · block-source *Read-only*
   layer 5 (only allow-listed commands, to the mass-storage interface). `find_bot` takes the first
   BOT interface of any configuration, but usbfs claims an interface number of the device's
   *active* configuration, and the code never checks that they are the same. On a device with
   several configurations whose active one is not the BOT one, `CLAIMINTERFACE` claims another
   function with that number, and the 31-byte CBWs (read commands only) are sent to that
   function's bulk OUT endpoint of the same address, if it has one: bytes to a non-storage function
   of the device. Android's `UsbDevice.getInterface` lists the interfaces of all configurations, so
   such a device passes both the attach filter and `isMassStorage`. Rare on sticks; not measured.
   Fix, within the contract: refuse a device with more than one configuration (`Unsupported`,
   with the count in the message; G31 lists what is not read). Asking the active configuration
   (`GET_CONFIGURATION`, a standard IN request) adds a control request to the contract's list:
   owner. Test: a descriptor set of two configurations in `descriptors/tests.rs` (or a check in
   `Usbfs::open` on `find_bot`'s result, tested on its pure part). (D) **Fixed** by session D:
   `find_bot` refuses a device of more than one configuration (`DescriptorError::Configurations`,
   mapped to `Unsupported`); G31 lists it.
6. **should** · `tools/app/rust/src/error.rs:73-96`, `jni.rs:36-37` · rule 1 (duplicated
   logic, magic numbers): review-goal4 finding 17 again, in a new crate. `errno_kind` defines ten
   errno values by hand (`ENOENT = 2` ... `ENOKEY = 126`) and `jni.rs` `EIO = 5`, though the
   engine's `Errno` is linked and `block-source` and `bot.rs` use it. The `EIO => Kind::Io` arm
   repeats the default arm. Fix: match on `Errno::X.get()` values; `EIO` for `ErrnoException`
   from the same place. Test: the existing `errnos_and_source_errors_have_their_kinds`, extended to
   every arm. (E) **Fixed** in b245a7d: `errno_kind` and `ErrnoException`'s errno from
   `Errno::X.get()`, the `EIO` arm gone, the test over every arm and every `SourceError`.

## Findings: nits, fix when the area is touched

### tools/app/rust

7. **nit** · `registry.rs:175` · contract "no panics across the boundary". `self.vol.as_mut()
   .expect("checked above")` holds (the `vol()` call above returned `Ok`), but is a panic site
   reachable from every query; restructure (`let Some(vol) = self.vol.as_mut() else { .. }` once at
   the top) and drop it. (C) **Fixed** in 95cf115.
8. **nit** · `registry.rs:378-386` · plan-goal5 1.5. After any `Io` or `Timeout`, `on` reads 512
   bytes once more to learn whether the device is gone. On a device that times out but is not gone,
   that probe can take up to two command timeouts and a reset more (30 + 5 + 30 s, `Timing::LINUX`)
   on the engine thread. Fix: probe only on `Io` (a timed-out device answers `Timeout` again), or
   ask the source's sticky state without IO. (C) **Fixed** in 738327d (probe only on `Io`; unit
   tests of `on` with a source that counts its reads).
9. **nit** · `registry.rs:91` (`known`) · not measured. Every entry ever listed stays in memory for
   the life of the open; a fully browsed large tree keeps every name. Record as a gap if a
   measurement shows it matters; no fix now. (C, defer) **Tracked as [G36](../gaps.md#g36-known-map-in-registryrs-grows-unbounded-while-a-volume-stays-open)** (owner decision 2026-12-22): not measured yet.
10. **nit** · `api.rs:26-42` · rule 5. `LAST_ERROR` is set by a failed open and never cleared, so
    the status text shows "Last failure" of a stick that since opened. Fix: clear it on a
    successful open, or say when it happened. (C) **Fixed** in 7143b75 (cleared by a successful
    open).
11. **nit** · `jni.rs:121` · rule 1 (ignored errors). `let _ = self.try_throw(...)`: an `Err` means
    an exception is pending already, which is the right outcome, but nothing says so. Fix: a
    `match` with that reason, or a line. (E) **Fixed** in de664a0: an `if let` that logs, with
   the reason.
12. **nit** · `jni.rs:146-149` · rule 5. `rust_string` makes every string failure `NotFound`; a null
    device name in `UsbVolumes.open` is thrown as "NotFound: no USB device name (null)". Fix: the
    caller passes the kind (`Internal` for a null Java should not pass). (E) **Fixed** in
    5766245: document ids `NotFound`, the app's own arguments `Internal`, mode and projection
    `Unsupported`.
13. **nit** · `jni.rs:1-14` · rules 1 and 4. The module doc repeats jni-boundary's *The calls* table
    (a second copy to keep in step) and its line 6 runs past the width of the rest. Fix: point to
    the contract and keep only what the contract does not say. (E) **Fixed** in 30369cd.
14. **nit** · `api.rs:57-92` · tests for tricky branches. `open_usb`'s mapping of `OpenError` and
    `InitError` to kinds has no host test. On Linux it can be tested with a descriptor that is not
    usbfs (a regular file: `Descriptors` or `Interface`), as `usbfs/tests.rs`
    `usb_usbfs_open_not_usbfs` does one layer down. (E) **Fixed** in eed0b92: `usbfs_kind` and
    `init_kind`, every arm tested; `open_usb` on regular files and a directory.

### tools/fs-read

15. **nit** · `fs-read/src/lib.rs:275` · block-source *Rules* ("arithmetic on offsets is checked").
    `start + MAX_IO_SIZE as u64` can overflow when `bi_size` (from the disk) and `offset` are both
    near `u64::MAX`. The JNI caller passes an offset of at most `i64::MAX`, so the app cannot reach
    it; `read_at` is public with a `u64`. Fix: `saturating_add`. (C) **Fixed** in 5af9834.
16. **nit** · `fs-read/src/lib.rs:410-416` · rule 5, hostile disks. One entry whose lookup fails
    (a damaged dirent) fails the whole listing: the directory cannot be opened at all. Fix, if the
    owner wants partial listings: skip and log the entry; else record in gaps. (C, defer)
    **Recorded** as G35 by session C.
17. **nit** · `fs-read/src/read.rs:41, 54, 56` · rule 5. The engine's `BchError` is turned into a
    `String`, so `AppError::fs` gives every failed data read `Io`; a gone device is recovered only
    by finding 8's probe. Fix with G20 (the read moved into the engine): keep the `BchError`. (C)
    **Recorded** in G20 by session C.

### tools/block-source (USB)

18. **nit** · `disk.rs:159, 198`, `bot.rs:254, 391, 509, 532` · rule 1. `SourceError::Io(IoCause::Os(
    errno(..)))` is built in six places, two with their own `i32::from(Errno::X.get())`. Fix: one
    helper next to `bot.rs`'s `errno`. (D) **Fixed** by session D: `usb::os_error` and
    `TransferError::os_error`.
19. **nit** · `scsi.rs:364-365`, `bot.rs:379-386` · rule 1. `Sense::deferred` is parsed and never
    read: a deferred error (about an earlier command) is acted on as if it were this command's.
    Fix: decide (fail, as now, with the word "deferred" in the message; or drop the field). (D)
    **Fixed** by session D: acted on as now; `Sense`'s `Display` says "deferred", in both log
    lines of `Bot::command`.
20. **nit** · `usbfs.rs:318` · rule 1 (casts). `length: data.len() as u16` truncates silently; the
    comment says BOT's requests carry at most one byte. Fix: `u16::try_from`, an `Os(EINVAL)` error.
    (D) **Fixed** by session D: `control_length`, tested.
21. **nit** · `usbfs.rs:272-275` · rule 1 (*Overly broad `unsafe`*). One `unsafe` block holds the
    pointer arithmetic (`add(offset)`) and the call of `bulk_piece`. Fix: two blocks, each with its
    `SAFETY` line. (D) **Fixed** by session D.
22. **nit** · `usbfs.rs:235-246, 424-438` · not measured. The kernel's driver unbound by
    `USBDEVFS_DISCONNECT` is never bound again: not when the claim then fails, not on drop. The
    stick has no kernel driver until it is plugged in again (probes/usb.md saw vold's "disk with no
    volume"). Harmless for read-only; record the behaviour in probes/usb.md or G30. (D)
    **Recorded** by session D in probes/usb.md *Limits*.
23. **nit** · `tools/block-source/Cargo.toml:7`, `src/lib.rs:4-5` · rule 4. The description says
    "FileSource, a regular file read-only" and the crate doc calls `usb` "the start of the USB
    source"; the USB source is complete. (D) **Fixed** by session D.

### Java (tools/app)

24. **nit** · `UsbVolumes.java:155-165` · rule 11. The connection is closed only on `IOException`;
    an unchecked exception or error from the native `open` (a pending `OutOfMemoryError` from a
    string) leaks it. Fix: close in a `finally` unless it was stored in `OPEN`. (F)
    **Fixed** in 47baa1d: closed in a `finally` unless stored.
25. **nit** · `src/debug/.../ProviderCheck.java:87-88` · rules 1 and 12. `File.delete()`'s result is
    ignored; a stale result left behind would be read by the script as this run's. The temporary
    file and rename make this unlikely; check the result or fail. Debug-only. (F)
    **Fixed** in f1ec4de: a file left in place fails the check ("removing the last result").

### Contracts and documents

26. **nit** · `docs/contracts/documents-provider.md:69` · factual. *Checks* says the image test lists the root with
    "`FLAG_LOCAL_ONLY` only"; the test checks 18 (`FLAG_LOCAL_ONLY | FLAG_SUPPORTS_IS_CHILD`,
    `tests/image.rs:183-185`), as *Roots* says. Fix: a factual correction with a revision row. (F)
    **Fixed** in dda1933, with a revision row.

### Tests

27. **nit** · `tools/app/rust/tests/image.rs` · test coverage. No test opens the same filesystem
    twice in one process (finding 1) or a filesystem with its key in the clear (finding 3); both
    belong to those fixes. (A, C) The key-in-the-clear half **Fixed** in c1986f6
    (`check_clear_key`); the reopen half **Fixed** in c23544b (`check_reopen`).

## Not findings

- Read-only (rule 6, block-source layers 1 and 5): a CDB is built only from the seven-command
  `Command` enum, all data-in or no data, decoded strictly by `Command::decode` in the sim; the
  only control requests are GET MAX LUN, the BOT reset and clear halt. The engine is opened only by
  `fs_read::open_engine` (`read_only`, `nochanges`). The provider refuses every write mode and every
  write call in Java and in Rust.
- Every `unsafe` block in `jni.rs`, `android-glue/src/jni.rs`, `log.rs` and `usbfs.rs` has a
  `SAFETY` line, and all but finding 21 are one call wide. The fd of `UsbVolumes.open` and
  `runUsbSmoke` is borrowed for the call and duplicated (`fcntl_dupfd_cloexec`) before it is kept,
  as jni-boundary *Ownership* asks; `Usbfs` releases the interface and closes only its duplicate.
- Panics: every JNI entry runs the work inside `caught` (calling thread) and `run` (engine thread);
  the first panic poisons (`android-glue/tests/poison.rs`). The JNI glue around them has no
  indexing or `unwrap`. The workspace has no `panic = "abort"` profile.
- Hostile input: descriptor parsing checks every length before use and always advances; CSW,
  sense, INQUIRY and capacity parsing is total; document ids parse only in their canonical form;
  image names cannot leave the files directory; `Provider.read` refuses a negative offset or size
  and a size above the array. `pieces` relies on a block size dividing `MAX_IO_SIZE`: the engine
  accepts only powers of two from 512 to 32 KiB (`bcachefs-tools/fs/opts.rs:159`).
- Lock order: `UsbDisk`'s one mutex and `LAST_ERROR` are never held together; the registry lives on
  the engine thread only. A long read delays listings (one engine thread, one proxy handler
  thread): accepted in plan-goal5 1.5.
- `ProviderCheck` (312 lines) holds logic in Java (hashing, the manifest format): debug-only, by
  owner decision 2026-12-20 (S9 option A), not in the release APK (android-build.sh checks).
- `jni.rs` of both crates is out of SonarCloud's coverage (`sonar-project.properties`): it runs only
  on Android, where the tablet self-check drives every call.
- Workflows pin every action by commit SHA; scripts in scope carry the rule 7 header, usage and
  argument checks.

## Proposed fix sessions, in order

Each is one area, small, with its own commits, unit tests for every changed branch (SonarCloud's
new-code gate: 80% coverage), and `scripts/ci.sh` at the end. None needs the tablet; finding 1 and 2
are worth a `usb-provider-smoke.sh --phase image` run after, if the owner's brief says so.

| # | Session | Findings | Owner first | Notes |
|---|---|---|---|---|
| C | `g5-fix-fs-read`: key decision, lookup, registry nits | 3, 4, 7, 8, 10, 15; 9, 16, 17 recorded | no | **Done** 2026-12-21: `read_super` and `key_for` share one predicate; `Volume::lookup`; fs-read and app tests |
| D | `g5-fix-usb`: one configuration, USB nits | 5, 18-23 | no (the refusal); yes for `GET_CONFIGURATION` | **Done** 2026-12-21: more than one configuration refused in `find_bot`; 22 recorded in probes/usb.md |
| E | `g5-fix-errno-jni`: errno from the engine, JNI nits | 6, 11-14 | no | **Done** 2026-12-21: `Errno` from the engine; `open_usb` kind tests on regular files and a directory |
| A | `g5-fix-replug`: documents of an earlier open | 1, 27 | **yes**: option (a) or (b) | **Done** 2026-12-21: option (b), handles bound to the volume's open; image test reopens |
| B | `g5-fix-g33`: symlink to a directory | 2 | **yes**: option (a), (b) or (c) | **Done** 2026-12-21: option (a), the target's id under the link's name; the links image; G33 closed |
| F | `g5-fix-java-docs` | 24-26 | no | **Done** 2026-12-21: the connection closed in a `finally`; stale results fail the check; *Checks* says flags 18 |

Goal 5's checkmark and G26's closure (E13): after A (the must). B, the open G33, is the owner's call:
before the checkmark, or as the first item after it.

**State, 2026-12-21 (session F):** all 27 findings settled. Fixed: 1-8, 10-15, 18-21, 23-27.
Recorded as gaps: 16 (G35), 17 (G20). Settled as the finding asked: 9 (no fix until a measurement
shows it matters; not measured), 22 (in probes/usb.md *Limits*). Goal 5 checked, G26 closed.
