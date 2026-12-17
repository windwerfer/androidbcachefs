# Choices

Engineering choices sessions made on their own, dated, with the reason; newest first, append-only.
They stand until the owner says otherwise. Owner decisions are in [decisions.md](decisions.md);
this file was split from it on 2026-12-16 (owner decision "decisions and contracts"), the entries
moved unchanged.

## 2026-12-17: taken by session g10-s1

- `block_source::bio::submit` prints nothing: it returns `Submitted` (`Done`, `Refused { op }`,
  `Malformed`, `Failed(SourceError)`) after completing the bio, and its caller (S2's
  `submit_bio`, which has the device) prints "refused" once per device. An out-of-range read stays
  quiet, as `blkdev.rs` keeps probes quiet.
- A bio whose segments do not add up to `bi_size` is refused (`Malformed`, `BLK_STS_IOERR`)
  before any read.
- One helper `bounce(len)` in `mod.rs` (`try_reserve_exact`, failure `Io(NoMemory)`) serves
  `Aligned` and `bio::submit`; the `NoMemory` test calls it with `usize::MAX`, since a real
  allocation failure cannot be forced in a unit test.
- A bad geometry (block size, size 0, `blocks * block size` overflow, transfer limit 0) is
  `OutOfRange` (errno `EINVAL`): no new error kind.
- `bio::submit` has no unit test in S1 (building a `Bio` with segments in a test was not tried);
  S3's fault source tests it through the engine.

## 2026-12-17: taken by session fix-5

- The JNI export `Java_org_androidbcachefs_smoke_Engine_readTree` is an `unsafe extern "system"`
  fn with a `# Safety` section (clippy `not_unsafe_ptr_arg_deref`): only the JVM calls it, and the
  qualifier does not change the ABI. No lint is allowed away.
- Gradle locks every configuration and `--write-locks` reruns every task: an up-to-date task
  skipped aapt2's resolution once, and the next build failed verification.
- The pinned NDK, JDK and shellcheck are Linux x86_64 builds; the scripts stop on any other host
  (`need_linux_x86_64`) rather than pick builds by `uname -m`: no other host is in use.
- The NDK moves to `$ABFS/toolchain/ndk-r27c`, so the hand-made `$ABFS/ndk` (identical) is not
  trusted as already checked.
- The encrypted test image is formatted with `--no_passphrase`, filled, then given a passphrase by
  `bcachefs set-passphrase` (format skips `--source` with a passphrase, docs/pitfalls.md).
- Our files say `GPL-2.0-only`, SPDX's current id for what `GPL-2.0` meant; the licence is the
  same.

## 2026-12-14: taken by session android-compile-1

Engineering choices of that session, recorded here when HANDOFF.md was cut down. They stand until
the owner says otherwise.

- linux-keyutils: a fixed copy in `third_party/` (bionic's errno) through `[patch.crates-io]`;
  upstream still had the bug in 0.2.6 and main. See gap G2.
- `pwritev2()`: bionic has it from API 33 only, so patch 0003 does without it; `submit_sync()` does
  an `fdatasync()` after a FUA write anyway.
- The static C libraries are built position-independent: without it liburcu's thread-locals do not
  link into a shared library.
