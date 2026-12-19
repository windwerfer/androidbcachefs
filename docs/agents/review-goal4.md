# Code-quality review, goal 4

Session goal4-review, 2026-12-19, at 7c825c6 (pin 66f0d49, patches 0001-0009). Review only: no
code, script, build or patch was changed. Measured against
[code-quality](../contracts/code-quality.md) (rules 1-13), the contracts it links where a rule
needs them ([jni-boundary](../contracts/jni-boundary.md)), and, for the lines patches 0006-0009
add to upstream files, upstream's `bcachefs-tools/AGENTS.md` (*Comments*, *Code style*), which
wins there.

In scope: `tools/block-source`, `tools/smoke-walk`, `tools/host-smoke`, `tools/android-smoke`
(Rust, Java, Gradle, manifest), `scripts/`, patches 0006-0009. Not reviewed: `tools/seccomp-probe`
(C), upstream code outside our patches' lines, patches 0001-0005.

Severity: **must**: a contract rule broken in a way that can do harm; **should**: a rule broken,
fix it; **nit**: small, fix when the area is touched. "Group" names the fix session below.

Counts: **1 must, 11 should, 34 nit** (46). Per area: android-smoke Rust 1/1/5, smoke-walk 0/2/7,
block-source 0/2/2, host-smoke 0/0/4, Java and Gradle 0/1/5, scripts 0/2/9, Rust formatting 0/1/0,
patches 0/2/2.

Open after the fix sessions (2026-12-19): **0 must, 0 should, 1 nit** (1): 45, deferred to the
upstream offer (session K). Deferred or recorded, not fixed: 14 (G11), 27 and 29 (G21).

## Findings

### tools/android-smoke/rust (the JNI library)

1. **must** · `tools/android-smoke/rust/src/lib.rs:105-107, 119, 136-143, 163-164` · jni-boundary
   *Ownership* ("Rust `dup()`s an fd it keeps after the call returns"), rule 11. The descriptor
   *number* goes to the engine thread in a `Job`; the `File` that owns it is dropped when
   `read_image_in` returns. After `REPLY_TIMEOUT` the caller returns while the job may still be
   queued behind a hung one; the engine thread then reopens `/proc/self/fd/N` of a number that is
   closed or already reused by another file, and reads that file. Read-only still holds; the
   wrong file is read. Fix: make the `FileSource` (`from_fd`) on the calling thread and send the
   source in the job, or move an owned `File` into the job. (group A) **Fixed** in d927972: the job carries the
   source; test `image_source_outlives_the_callers_descriptor`.
2. **should** · `lib.rs:107, 153, 225` · rule 1 (one job, one place). Panics are caught three
   times: `caught` at the JNI entry, `unpoisoned` in `read_image_in` and `unpoisoned` on the engine
   thread. The middle one adds nothing (the engine thread checks the poison and catches its own
   panic; the entry catches the rest). Fix: drop the middle wrapper. (A) **Fixed** in d927972.
3. **nit** · `lib.rs:154-156` · rule 1 (ignored errors). A result that arrives after the timeout
   is dropped with an empty `if`; logcat is somewhere to say it. Fix: log it. (A) **Fixed** in d927972.
4. **nit** · `lib.rs:166` · rule 1. `CString::new(format!("fd:{fd}"))` cannot fail; the error arm
   is dead text. Fix: state the invariant (`expect`). (A) **Fixed** in d927972.
5. **nit** · `lib.rs:36` and `scripts/android-smoke.sh:28` · rule 1 (magic numbers). The library
   waits 600 s for the engine, the script 180 s for a result; neither names the other. Fix: one
   derived from the other, or a line saying why they differ. (A) **Fixed** in d927972 (a line each side).
6. **nit** · `lib.rs:282-287` · tests clean up. `unwritable_directory_is_reported_on_screen`
   leaves its `scratch("gone")` directory in the temporary directory. Fix: remove it. (A) **Fixed** in d927972.
7. **nit** · `lib.rs:119` · readability. `Job` is a tuple; named fields say what each part is. (A) **Fixed** in d927972.

### tools/smoke-walk

8. **should** · `tools/smoke-walk/src/lib.rs:209` · rule 1 (ignored errors), rule 6. `let Ok(..)
   = fs::metadata(..) else { continue }` skips a descriptor on *any* error, not only the one the
   comment names (closed since the listing, `NotFound`). An `EACCES` or `EIO` there would drop a
   descriptor from the read-only check, the check that proves rule 6. Fix: continue on
   `NotFound` only, fail on anything else. (B) **Fixed** in f7b0276 (no test: an `EACCES` on
   `/proc/self/fd` cannot be made without privileges).
9. **should** · `tools/smoke-walk/src/read.rs:1-48` (and `MAX_IO_SIZE`, `:19`) · rule 1
   (copy-paste of upstream code instead of reuse), rule 3. The read is the CLI's `read()` from
   `src/wrappers/io.rs` mirrored; [gaps](../gaps.md) G10 states the fact but no gap holds it as
   open work with a fix. Upstream's copy lives in the CLI crate, not in `bcachefs-kernel`, so
   reuse needs a small upstream change. Fix now: record a gap with the proposed fix (move the
   read into `bcachefs-kernel` as a patch, offered upstream with the block-source series). (B)
   **Fixed** in 988bdf5: gap G20 with the proposed fix, named in `read.rs`; the move is open.
10. **nit** · `lib.rs:215-217` · rule 5. A `flags:` line that does not parse is reported as "no
    flags line". Fix: two messages. (B) **Fixed** in f7b0276 (`fdinfo_flags`, tested).
11. **nit** · `lib.rs:202-203` · rule 1 (one place). `O_ACCMODE` and `O_RDONLY` are defined by
    hand, as `block-source` defines errno values (finding 17). Fix: name where they come from
    (Linux uapi) in the same way in both crates, or reuse a definition the engine exports. (B)
    **Fixed** in f7b0276: the engine exports no open flags, so a comment names the uapi header;
    `block-source` follows in C.
12. **nit** · `lib.rs:70` · readability. `Names(Vec<Vec<u8>>, u64)` used as `.0` and `.1`. Fix:
    named fields. (B) **Fixed** in f7b0276.
13. **nit** · `lib.rs:81, 168-172` · rule 1 (workaround without a recorded reason). readdir's
    inode is thrown away and every name is looked up again; why (a lookup gives the
    `SubvolInum`, crossing into subvolumes) is not written where a reader would "fix" it. Fix: one
    line of why, or use readdir's inode where it suffices. (B) **Fixed** in f7b0276 (the line).
14. **nit** · `lib.rs:38` · rule 5. Errors are `String`s. Fine for a smoke walk; the walk is
    shared with the app, whose boundary needs error kinds (jni-boundary *Errors*, G11). Fix: when
    the app's first real call is built, not now. (B) **Deferred** to that call (G11).
15. **nit** · `lib.rs:258` · rule 5. `open_engine(&[])` names the image `""` in its error
    (": no device to open"). (B) **Fixed** in f7b0276 ("no block source to open", tested).
16. **nit** · `lib.rs:275-276` · rule 1 (ignored errors). `io_buf`'s error is discarded and the
    message assumes it was memory. Fix: include the error. (B) **Fixed** in f7b0276.

### tools/block-source

17. **should** · `tools/block-source/src/file.rs:101-105` · rule 1 (duplicated logic, magic
    numbers). `ENXIO`, `ENODEV` and `EIO` are redefined as literals although the engine's `Errno`
    (`bcachefs_errno`, already linked through `bcachefs-kernel`) has them. Fix: compare with
    `Errno::ENODEV.get()` and so on. (C) **Fixed** in 912d002 (`ENODEV`, `ENXIO`, `EIO` from the
    engine's `Errno`; the literals are gone).
18. **should** · `file.rs:96, 127` (and the engine's own `eprintln!`, e.g. patch 0007's
    "read-only source:") · rule 5. A source's error detail (path, offset, OS error) goes to stderr
    only; the engine sees only an errno. In an Android app stderr is not kept (`/dev/null` for app
    processes; not measured on the tablet here), so the app loses the one message that says what
    failed. No gap records this. Fix: record a gap; then either route stderr to logcat inside the
    library (a pipe pump: needs `pipe`/`dup2`, so `libc` or `rustix` as a direct dependency, an
    owner question) or a log hook in our crates. (E) **Fixed** in 981a411 (gap G22) and 7610fde
    (a pipe pump to logcat in the library, `rustix` direct on Android; owner decision 2026-12-19;
    not yet run on the tablet).
19. **nit** · `file.rs:126-127` vs `:96` · rule 1. Two `eprintln!` sites for read errors in the
    same format. Fix: one helper. (C) **Fixed** in 912d002 (`read_error`, the one print).
20. **nit** · `src/file/tests.rs:38`, `tools/host-smoke/src/fault.rs:75` · rule 1 (magic numbers).
    `512` where `FILE_BLOCK_BYTES` (or a named test constant) is meant. (C) **Fixed** in 0ab4b6d
    (`FILE_BLOCK_BYTES` in `file/tests.rs`; `BLOCK` in `fault.rs`'s tests, whose `Zeroes` is no
    file).

### tools/host-smoke

21. **nit** · `tools/host-smoke/src/main.rs:14-15` and `:34-35` · rule 1, rule 4. The usage text
    is written twice (module doc and `USAGE`). Fix: keep `USAGE`. (D) **Fixed** in 17f57a3 (the
    module doc points to `USAGE`).
22. **nit** · `main.rs:89-97` · rule 1. `out.exists()` then `create_dir_all`: a check and an act
    that can race, and parents are made silently. Fix: `fs::create_dir`, which fails if it
    exists. (D) **Fixed** in 881a2eb (`AlreadyExists` keeps the "exists" words; a missing
    parent is an error; host-smoke.sh makes every parent).
23. **nit** · `main.rs:155-194` · rule 5. Any malformed or unknown option gives the bare usage, not
    which argument was wrong; `--typo OUT` takes `--typo` as the image. (D) **Fixed** in dd829ff
    (the wrong argument named before the usage, unknown `--` options refused, exit 2 kept; six
    `parse_args` tests).
24. **nit** · `fault.rs:129-142` · rule 1. The data-carrying preflush test repeats `submit()`'s
    set-up (fault, named source, open). Fix: share it. (D) **Fixed** in 5a33266 (`open_counted`).

### The Java glue, manifest and Gradle (tools/android-smoke)

25. **should** · `tools/android-smoke/app/build.gradle.kts:11-17`, `scripts/android-toolchain.sh:
    13-30`, `scripts/seccomp-probe-app.sh:19-20`, `scripts/android-ndk.sh:18` · rule 1 (one
    place). The SDK pins (platform 36, build-tools 36.0.0, minSdk/API 29) are spelled in four
    files with nothing checking they agree; a pin move must find every copy
    ([android-build](../android-build.md) lists them, it does not enforce them). Fix: variables
    exported by `android-toolchain.sh`, passed to Gradle as properties, or a check. (G)
    **Fixed** in f3c2df3 (`ANDROID_MIN_SDK` in `android-ndk.sh`, `ANDROID_COMPILE_SDK` and
    `ANDROID_BUILD_TOOLS` in `android-toolchain.sh`; Gradle `-Pabfs*`, aapt2 flags).
26. **nit** · `SmokeActivity.java:16-17` · rules 1 and 8. `TAG` and `IMAGE` repeat the library's
    `TAG` and `IMAGE` (and the script's `TAG`); the Java `IMAGE` exists only for the status line.
    Fix: a status line without the name, or the thread's name without the tag. (H) **Fixed** in
    0c4b277 (neither in Java; the script's `TAG` names the library's as its owner).
27. **nit** · `SmokeActivity.java:28-33` · rule 11 (one owner). A configuration change recreates
    the activity and starts a second read; the old thread keeps the old activity. Harmless for the
    smoke test; the real app needs one owner of the work. Record, fix in the real app. (H)
    **Recorded** in 753f2f5 (G21, a line in `onCreate`).
28. **nit** · `app/src/main/AndroidManifest.xml:2`, `res/values/strings.xml:2` · licence lines.
    `GPL-2.0` (a deprecated SPDX id) where every other file of ours says `GPL-2.0-only`;
    `gradle.properties` has no SPDX line. (H) **Fixed** in 6f83ce5.
29. **nit** · `AndroidManifest.xml:10` · read-only scope. The activity is exported with no
    permission: any app on the device can start a read. Fine for the smoke app; the real app's
    entry points must not be. Record for goal 5. (H) **Recorded** in 753f2f5 (G21, a manifest
    comment; the export is kept, the script starts it with `am start`).
30. **nit** · `build.gradle.kts:22-24`, `app/build.gradle.kts:25` · rule 4. The comments and the
    error say `scripts/android-smoke.sh` builds the app; `scripts/android-build.sh` does. (G)
    **Fixed** in 9ebb4b5 and 3b20a8a (`settings.gradle.kts` said it too).

### scripts/

31. **should** · `scripts/make-test-image.sh:41-44, 51` · rule 7, AGENTS.md 1.5. The guard
    accepts `OUTDIR` equal to `$ABFS/` or `/tmp/` itself and paths with `..` (`/tmp/../home/x`),
    and the script then runs `rm -rf "$OUT"`. `upstream-canary.sh:29-31` guards `CANARY` with
    `?*` but also lets `..` through. Fix: one `lib.sh` helper that resolves the path
    (`realpath -m`) and requires a component below `$ABFS` or `/tmp`; both scripts use it. (F)
    **Fixed** in 937e453 and 70ca0ca (`lib.sh` `scratch_dir`).
32. **should** · `scripts/android-env.sh:19`, `android-ndk.sh:26`, `android-deps.sh:62`,
    `android-build.sh:26` · rule 1 (one place). The NDK's `toolchains/llvm/prebuilt/linux-x86_64`
    path is written in four scripts. Fix: `env.sh` exports it once (`NDK_BIN`, the sysroot). (G)
    **Fixed** in 3acbe1d (`NDK_BIN`, `NDK_SYSROOT` in `env.sh`).
33. **nit** · `android-check.sh:7-10` · rule 1. Sources `lib.sh` twice (`android-env.sh` already
    does). (F) **Fixed** in f27a7f6.
34. **nit** · `ci.sh:13, 19` · rule 7. Runs `android-ndk.sh` (a download when cold) before its own
    usage check. (F) **Fixed** in 2da48e5.
35. **nit** · `apply-patches.sh`, `export-patches.sh`, `android-deps.sh`, `keyutils-check.sh`,
    `seccomp-probe.sh`, `seccomp-probe-app.sh` (no argument check); `host-smoke.sh:22-26`
    (`--expect` with no value dies on "unbound variable", extra arguments ignored) · rule 7. The
    other scripts refuse unknown arguments with their usage line. (F) **Fixed** in 156fb54.
36. **nit** · `host-smoke.sh:154-155, 163-164` · rules 1 and 5. `bcachefs list ... 2>/dev/null |
    grep -c || true`: if `list` fails, the gate fails as "no extent is compressed" or "1 btree
    node", not with the real error. (F) **Fixed** in 0cc9174 (`count_listed`).
37. **nit** · `seccomp-probe-app.sh:36, 39, 44, 53` · rules 1 and 7. `keytool`'s errors go to
    `/dev/null`; a failed uninstall in the trap is not reported; `30` is written twice. (F)
    **Fixed** in 4af013e (`WAIT_S`); not run, it needs the tablet.
38. **nit** · `keyutils-check.sh:9, 18, 51` · rule 1. The crate version `0.2.6` is written three
    times. (F) **Fixed** in 34a4c2a.
39. **nit** · `android-deps.sh:59-64` · rule 5. `zlib.pc`'s version comes from a `sed` on
    `zlib.h`; if the pattern misses, the version is empty and nothing fails. (F)
    **Fixed** in aabaeb9.
40. **nit** · `export-patches.sh:20-21` · rule 5. `patches/*.patch` is deleted before
    `format_series` runs; a failure leaves `patches/` empty (git restores it). Fix: export to a
    temporary directory, then replace. (F) **Fixed** in 45c79b1.
41. **nit** · `lib.sh:1-5`, `android-env.sh:1-4`, `android-toolchain.sh:1-8` · rule 7 wording.
    Sourced files rightly have no `#!/bin/bash` or `set -euo pipefail` (they take the caller's)
    and two have no usage line; rule 7 does not say sourced files differ. Contract wording, not
    code: see *For the owner*. **Fixed** in bf0fdfc (owner decision 2026-12-19: rule 7 says what
    a sourced file carries; `lib.sh` and `android-env.sh` name what they set).

### Rust formatting (all of tools/)

42. **should** · every `.rs` file in `tools/` · "How a change is judged" (would upstream take
    it). No formatter gate: all nine files differ from `rustfmt` (edition 2024 defaults;
    `rustfmt --check` per file, nothing written), 19 lines exceed 110 columns (e.g.
    `smoke-walk/src/lib.rs:6, 290`, `host-smoke/src/main.rs:69`), and the inline Python in
    `scripts/` has no lint either. Upstream has a `rustfmt.toml` but its own tree is not
    rustfmt-clean, so there is no upstream rule to follow. Fix: a `tools/rustfmt.toml` (choice
    recorded in choices.md), one formatting-only commit, `cargo fmt --check` in `lint.sh`. (I)
    **Fixed** in fb1ace7 (`tools/rustfmt.toml`, choices.md), 1b67c8e (`cargo fmt`, formatting
    only), 0c676ad (`lint.sh`). The inline Python in `scripts/` still has no lint.

### Patches 0006-0009 (upstream-bound lines)

43. **should** · `patches/0006-...patch:367, 378`, `:51, 53, 87`; `0007-...patch:146` · rule 4
    and upstream *Comments* ("No SAFETY comments"; "no doc comments that restate a name or
    signature"). 0006 adds two `/* SAFETY: ... */` comments and name-restating doc comments
    (`/// Its block in bytes.` on `block_size`, `/// How many blocks it has.` on `blocks`,
    `/// The device it reads.` on `inner`, `/// Its block source, if it was opened from one.` on
    `source`). Fix: a comment pass on 0006-0009 against upstream's list, re-exported. (J)
    **Fixed** in 3a3467b.
44. **should** · `patches/0006-...patch:510-512, 75-82` · rule 5. Bad geometry is reported as
    `OutOfRange { offset: 0, len: block_size, size }`, whose text is "read of 512 bytes at 0 is
    outside the source's 0 bytes": an empty image file gives "x: not a block source: read of 512
    bytes at 0 is outside the source's 0 bytes". choices.md (2026-12-17) chose "no new error
    kind"; the message's cost was not weighed. Fix: a `Geometry { size, block_size }` variant
    (errno `EINVAL`) in 0006. (J) **Fixed** in 3a3467b ("bad geometry: 0 bytes in blocks of
    512"); the contract's error table in bf0fdfc (owner decision 2026-12-19).
45. **nit** · `0007` (supertraits on 0006's traits), `0009` (0006's flush rule) · upstream *Code
    style* ("clean and orthogonal"). Two later patches change what 0006 adds; kept apart on
    purpose for review (choices.md). Fix: fold them into 0006 when the series is offered
    upstream, not before. (K)
46. **nit** · `0009-...patch:68` · upstream *Code style* ("if something only has one caller,
    inline it"). `empty_preflush()` has one caller. (J) **Fixed** in 3a3467b.

## Not findings

- `Aligned`/`BlockRead` (about 240 lines of 0006, no caller in the engine yet) are in the
  upstream series by owner decision D3; see *For the owner* in HANDOFF.md.
- `kill_btree_node.rs` takes the descriptor inside the `damage` closure: a recorded choice
  (choices.md), not a larger diff than needed.
- `FileSource::from_fd` reopening `/proc/self/fd/N`: decision D7.
- The Java glue meets rules 8-10, 12, 13: no logic, the call runs off the main thread, the one
  string from Android is checked for null in Rust (`from_java`), a library that fails to load
  crashes the app visibly (recorded in HANDOFF), nothing secret is logged.
- Every `unsafe` block in our own Rust (the JNI library) is one call wide and has `// SAFETY:`.
- Every download in `scripts/` is checked against a pinned sha256 (`lib.sh` `fetch`,
  `keyutils-check.sh`).

## Proposed fix sessions, in order

Each is one area, small, with its own commits and gates (`scripts/ci.sh`).

| # | Session | Findings | Notes |
|---|---|---|---|
| A | `jni-fd`: the JNI library's descriptor and panic handling | 1-7 | the must first; host tests in `tools/`; the tablet run only if the owner asks |
| I | `rustfmt`: a formatter for `tools/` | 42 | before the other Rust sessions, so their diffs are formatted by the tool |
| B | `smoke-walk` | 8-16 | 9 is a gap entry plus a proposal, no patch yet |
| C | `block-source` | 17, 19, 20 | |
| D | `host-smoke` harness | 21-24 | |
| F | `scripts-safety` | 31, 33-40 | 31 first |
| G | `pins in one place` | 25, 30, 32 | touches scripts and Gradle; `android-build.sh` proves it |
| H | `java-glue` | 26-29 | tiny; 27 and 29 are notes for the real app |
| J | `patch-style`: 0006-0009 against upstream's rules | 43, 44, 46 | patches re-exported; block_source tests and host-smoke |
| E | `android-logging` | 18 | gap first; the fix needs an owner answer if it adds `libc`/`rustix` |
| K | at the upstream offer | 45 | only when the owner says to offer the series |
