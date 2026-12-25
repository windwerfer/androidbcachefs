# Code-quality contract

> **Status:** draft · **Last updated:** 2026-12-21 · adapted from winbcachefs's code-quality contract

## The owner's direction

Given by the owner (Thomas) for winbcachefs on 2026-12-06 and adopted here:

"We prefer good code, no shortcuts. Upstream (Kent Overstreet) is an experienced low-level
programmer and will reject sloppy work. Keep the upstream diff minimal and easy to maintain as a
fork. But when a slightly larger upstream change gives a clearly better design that is easy to
watch, take the better design. Rewriting something beats keeping messy code."

This is the bar for every change, and for judging what is already there.

## Scope

| Code | Rules that apply |
|---|---|
| Our own code: `scripts/`, `tools/`, later our Rust crates and the Android layer | this contract |
| Files the patch series adds | this contract, and upstream's `AGENTS.md` (upstream wins where they differ) |
| Upstream files the series edits | upstream's style; this contract only for the lines we change. Never tidy, reformat or re-comment an upstream file |
| `third_party/` | unchanged except for the recorded change (its `PROVENANCE`) |

## Rules for all code

1. **No shortcuts.** A shortcut is any of these:
   - *Copy-paste* of upstream code instead of reuse. Reuse upstream through a `cfg`, a small hook
     or a path; never fork a file.
   - *Duplicated logic* in our own code: one job, one place.
   - *Hacks and workarounds without a recorded reason.* Allowed when the reason is written down
     (docs/gaps.md, docs/pitfalls.md, docs/agents/choices.md or decisions.md) and the code links to it where a reader would
     otherwise "fix" it.
   - *TODO-papering:* a `TODO`, `FIXME`, a stub that pretends to work, or a silently skipped test in
     place of the work. Open work is a gap in docs/gaps.md; a stub fails loudly.
   - *Overly broad `unsafe`:* an `unsafe` block wider than the one FFI call or raw-pointer
     operation that needs it, or `unsafe` where a safe API exists. Each block has a `// SAFETY:`
     comment.
   - *Ignored errors:* `let _ =`, `.ok()`, `unwrap_or_default()`, `runCatching {}` without a look
     at the failure, or a discarded exit status, where the failure means something.
   - *Magic numbers:* a literal whose meaning is not obvious at the site; name it once.
2. **Minimal upstream diff, with one exception.** Edits to upstream files stay as small as the job
   allows, `cfg`-only where possible, one subject per patch in `patches/`. When a slightly larger
   edit gives a clearly better design that is easy to watch on a rebase, take it, with a dated entry
   in decisions.md saying what it costs upstream and why it is better.
3. **Rewrite rather than keep messy code.** Messy code a change depends on is fixed in its own
   commit, or recorded as a gap with a proposed fix.
4. **Comments.** None unless truly necessary or clearly helpful: a non-obvious invariant, a safety
   argument, a link to the upstream behaviour being mirrored. A comment never restates the code,
   narrates history or holds design discussion; that goes to `docs/`.
5. **Errors are handled where they mean something**, and carry a message that says what failed and
   what to do next. Hostile or broken disks give an error, never a crash
   ([block-source](block-source.md)).
6. **Read-only.** No code path writes to a disk the user plugged in: no write call on a block
   source, no SCSI command that changes the medium, no journal replay that writes back.
7. **Shell scripts:** `#!/bin/bash`, `set -euo pipefail`, an SPDX line and a usage line at the
   top; tests are `[[ ]]`, not `[ ]` or `test` (shellcheck's require-double-brackets, SonarCloud
   shell:S7688); downloads are checked against a pinned sha256; nothing outside the repo and
   `/var/tmp/abfs` is written. A sourced file differs: it carries `# shellcheck shell=bash`, an
   SPDX line and what it sets, and no shebang or `set` (it runs in its caller's shell).

## Rules for the Java glue

There is no Kotlin (owner decision 2026-12-17). Java is minimal glue, only where Android requires
it: the Activity, USB permission, the DocumentsProvider's entry points, the notifications and their
service (owner, 2026-12-22, Q6). The app's logic is Rust; its real UI will be egui.

8. **No logic in Java.** Parsing, paths, metadata, caching of bcachefs data, error text and the
   result files live in Rust. Java turns calls from Android into calls across the
   [boundary](jni-boundary.md) and back.
9. **Never block the main thread.** Every call into Rust runs off the main thread (a worker
   thread, or the binder thread the provider is called on), but for the one that waits for nothing
   ([boundary](jni-boundary.md), *Threading*).
10. **Nulls are checked where they enter.** A value from the Android API that may be null is checked
    where it enters our code, not passed on.
11. **Resources are closed.** File descriptors, `UsbDeviceConnection`s and cursors are closed with
    try-with-resources or in one owner; ownership of an fd passed to Rust is stated per function.
12. **Exceptions are not swallowed.** A caught exception is logged with its cause or turned into a
    result the caller sees. No catch-all that returns an empty result.
13. **No secrets in logs.** Keys and passphrases are never logged or put in an `Intent`.

## Gates

The Android toolchain's pins (JDK, Gradle, AGP, SDK, minSdk 29) are in
[docs/android-build.md](../android-build.md). Rust in `tools/` is `cargo fmt` clean
(`tools/rustfmt.toml`) and passes `cargo clippy` with warnings as errors, and `scripts/*.sh` pass
shellcheck with its optional require-double-brackets check (`scripts/lint.sh`). The Java
gate is Android lint on the app (`scripts/android-build.sh`); there is no Java formatter
([gaps](../gaps.md) G16).
Today the gates are the ones in AGENTS.md section 3, and review. The code-quality review (roadmap
goal 4) is a dedicated session against this file.

## How a change is judged

Ask, in order: would upstream take this file as it is; is there one place for each job; does every
comment earn its line; could a reader find the reason for every workaround; does anything write to
the user's disk. A "no" (or, for the last, a "yes") is a finding.

## Revision history

| Date | Decision | Summary |
|---|---|---|
| 2026-12-25 | "the Java this needs (a service and the notification) is approved" (owner, 2026-12-22, Q6) | *Rules for the Java glue*: named |
| 2026-12-22 | factual correction | *Gates*: Android lint runs |
| 2026-12-21 | 2026-12-21 (owner, `[[ ]]` in the scripts) | Rule 7 and *Gates*: tests are `[[ ]]` |
| 2026-12-19 | 2026-12-19 (owner, review-goal4 finding 41) | Rule 7: sourced files |
| 2026-12-19 | factual correction | *Gates*: rustfmt on `tools/` (review-goal4 finding 42) |
| 2026-12-19 | "drop Kotlin" (owner, 2026-12-17) | Rules for Kotlin become rules for the Java glue |
| 2026-12-17 | factual correction | *Gates*: the lint gate (clippy, shellcheck) |
| 2026-12-16 | factual correction; "decisions and contracts" | *Gates*: where the pins are, G16; rule 1 names choices.md as a place for a reason |
| 2026-12-15 | "the contracts, first version" | First version, adapted from winbcachefs, plus Kotlin and shell rules |
