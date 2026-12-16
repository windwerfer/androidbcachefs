# Choices

Engineering choices sessions made on their own, dated, with the reason; newest first, append-only.
They stand until the owner says otherwise. Owner decisions are in [decisions.md](decisions.md);
this file was split from it on 2026-12-16 (owner decision "decisions and contracts"), the entries
moved unchanged.

## 2026-12-14: taken by session android-compile-1

Engineering choices of that session, recorded here when HANDOFF.md was cut down. They stand until
the owner says otherwise.

- linux-keyutils: a fixed copy in `third_party/` (bionic's errno) through `[patch.crates-io]`;
  upstream still had the bug in 0.2.6 and main. See gap G2.
- `pwritev2()`: bionic has it from API 33 only, so patch 0003 does without it; `submit_sync()` does
  an `fdatasync()` after a FUA write anyway.
- The static C libraries are built position-independent: without it liburcu's thread-locals do not
  link into a shared library.
