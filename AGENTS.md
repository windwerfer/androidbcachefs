# AGENTS.md: androidbcachefs

Rules for every contributor, human or AI. If a document disagrees with this file, this file wins.
If the code disagrees with a document, the document is the bug report: say so, do not silently
"fix" either side. Code bound for upstream bcachefs-tools also follows upstream's
`bcachefs-tools/AGENTS.md`; where the two conflict on upstream-bound code, upstream wins.

## What this project is

Read bcachefs on Android from a normal app: a USB OTG disk through the Android USB host API. The
product is **read-only**; write support is "later, not planned" and no document promises it or
gives it a phase or a date. Root, Shizuku, FUSE, kernel modules and other filesystems are not
goals. The engine is bcachefs-tools userspace (Rust) at the commit in `UPSTREAM`, changed only by
the minimal series in `patches/`. Rust for the core, the block backends and mass storage (SCSI
over USB bulk) and the app's logic, with egui for the real UI; no Kotlin; minimal Java only where
Android requires it (Activity, USB permission, DocumentsProvider entry points), joined over JNI
(uniffi preferred). Goals: [ROADMAP.md](ROADMAP.md). Today: [README.md](README.md).

## Start here (a fresh session, any CLI)

1. Read this file, then [HANDOFF.md](HANDOFF.md), [ROADMAP.md](ROADMAP.md),
   [decisions.md](docs/agents/decisions.md) (its *standing rules* entry of 2026-12-21: push,
   tablet, upstream, what waits for the owner's go) and the [contracts](docs/contracts/README.md).
2. Work on what the brief names, else on what HANDOFF's next step says (section 8).
3. End every session by updating HANDOFF.md (done, state, exact next step) and, for an owner
   decision the brief gives, decisions.md.

The repository carries every plan, decision and rule. Material for one particular bot or
launcher (quota rules, launchers, session transcripts) stays out of it.

## Orientation, in this order

| Read | Why |
|---|---|
| This file | the rules that must not be broken |
| [HANDOFF.md](HANDOFF.md) | where the last session stopped, the exact next step |
| [ROADMAP.md](ROADMAP.md) | the goals as gates, in order |
| [docs/gaps.md](docs/gaps.md) | every known shortfall: the work list |
| [docs/works.md](docs/works.md) | what is proved, with the command that proves it |
| [docs/contracts/](docs/contracts/README.md) | code quality, block source, JNI boundary, DocumentsProvider, test images |
| [docs/agents/decisions.md](docs/agents/decisions.md) | owner decisions; do not reopen them ([choices](docs/agents/choices.md): sessions' own) |
| [docs/pitfalls.md](docs/pitfalls.md) | what broke before, and the fix |
| [docs/probes/](docs/probes/) | measurements on the tablet |
| The code you will touch | read it before you edit |

What to read before a kind of change, beyond the list above:

| Change | Read |
|---|---|
| The engine, `patches/`, the pin | section 1.4, [android-build](docs/android-build.md) (*Moving the upstream pin*), upstream's `AGENTS.md`, G9 |
| `tools/smoke-walk`, the read path | [block-source](docs/contracts/block-source.md), G10, G13 |
| The JNI library or the Java glue | [jni-boundary](docs/contracts/jni-boundary.md), [code-quality](docs/contracts/code-quality.md) (Java glue rules), section 2 (Java growth) |
| Test images, host-smoke | [test-images](docs/contracts/test-images.md), G14, G19 |
| `scripts/`, gates, downloads | code-quality rule 7, section 3, [android-build](docs/android-build.md) |
| A dependency (crate, Gradle, C library) | section 1.6, [licences](docs/licences.md), G15, G17 |
| Anything on the tablet | sections 1.2 and 1.3, [test-images](docs/contracts/test-images.md), [probes](docs/probes/) |

## 1. Never break these

1. **Read-only.** Nothing we build writes to a disk the user plugged in.
2. **No IO on real devices.** Never `dd`, `mkfs`, `wipefs`, `blkdiscard`, partition, or write to any
   `/dev` node or block device, here or on the tablet. Tests use image files
   ([test-images](docs/contracts/test-images.md)). Only the owner opens a device, by a decision.
3. **Device tests** run only on the owner's tablet over adb, only when the brief says so, and touch
   only files the test pushed (and removes). No emulator.
4. **Upstream diff small and rebasable**: changes to upstream only as `patches/`; never edit,
   reformat or tidy an upstream file outside the series.
5. **No sudo, no special privileges**, nothing outside `~/androidbcachefs` and `/var/tmp/abfs`
   (and `/tmp`). `/workspaces` is root-owned and other projects there are read-only for us.
6. **Licences.** The engine is GPL-2.0, so is the app. A new dependency must be compatible; if
   unsure, ask the owner.
7. **No secrets** in the repository or the logs.

## 2. Working rules

- Understand before editing; keep changes narrow; no drive-by refactors.
- **Commit after every finished item**, small and path-limited (`git commit -- <paths>`, never `-a`
  or `add -A`). A session may be stopped at any moment; keep the top of HANDOFF.md
  current as you go (done, state, exact next step). Leave half-done work uncommitted and list it in
  HANDOFF.md; do not stash it.
- **Report only what ran**, where and when. A flake is recorded with its numbers; never silently
  rerun a gate until it passes.
- Keep docs in sync in the same commit as the change they describe.
- **No Kotlin; the Java glue stays minimal** (decisions 2026-12-16 and 2026-12-17): a new Java
  file, growth of the Java glue beyond the smoke activity, or any Java library in the APK goes in
  HANDOFF.md's "For the owner" section. `scripts/licences.sh` prints the Java line count and the
  APK's libraries, and fails on a Kotlin file.
- **The bcachefs-tools clone is not usable standalone**: patch 0001 points at
  `../third_party/linux-keyutils`. Build it only inside this repo, after `scripts/apply-patches.sh`.
- **android-check.sh takes about 5 minutes cold**: run it in the background with a log
  (`scripts/android-check.sh > /var/tmp/abfs/logs/android-check.log 2>&1`) and wait for it.

## 3. Gates

| Gate | Command |
|---|---|
| **All gates that need no device** | `scripts/ci.sh`: runs the rows below except the tablet tests and hosted CI, stops at the first failure (background, with a log; per-gate logs in `/var/tmp/abfs/logs/ci/`) |
| Engine for Android | `scripts/android-check.sh` (background, with a log) |
| Engine for the host | `cd bcachefs-tools && cargo check --locked -p bcachefs-kernel` |
| Android build, no device | `scripts/android-build.sh`: the `.so` (its JNI export and needed libraries checked) and the APK (background, with a log) |
| Documents and trailers | `scripts/docs-check.sh` |
| The keyutils copy | `scripts/keyutils-check.sh` (downloads the crate) |
| Lint (Rust and shell) | `scripts/lint.sh`: `cargo fmt --check` and `cargo clippy` on `tools/` (warnings are errors) and shellcheck 0.10.0 (fetched at a pinned sha256, with `require-double-brackets`) on `scripts/*.sh` |
| Host smoke test | `scripts/host-smoke.sh` (builds the CLI and `tools/host-smoke` first: cold, run it in the background; log `/var/tmp/abfs/logs/host-smoke.log`) |
| Android smoke test | `scripts/android-smoke.sh`, on the owner's tablet, only when the brief says so (section 1.3); background, log `/var/tmp/abfs/logs/android-smoke.log` |
| USB smoke test | `scripts/usb-smoke.sh`: the smoke app reads the owner's stick (decision E12); on the tablet, only with the owner present and when the brief says so; log `/var/tmp/abfs/logs/usb-smoke.log` |
| Provider smoke test | `scripts/usb-provider-smoke.sh`: the app's DocumentsProvider, checked inside the app; `--phase image` with the smoke image (no owner), `--phase walk`, `unplug` or `both` with the owner's stick (owner present); on the tablet only when the brief says so; log `/var/tmp/abfs/logs/usb-provider-smoke.log` |
| Hosted CI | GitHub Actions, `.github/workflows/`: `ci.yml` (docs, keyutils, actionlint, lint, host check and `tools/` tests, host smoke; then audit and SonarCloud), `build.yml` (NDK, engine for Android, both APKs), `codeql.yml`, `audit.yml`, `dependency-review.yml`, `sonarcloud.yml`. Runs on GitHub after the owner pushes, never from here |

The Android toolchain's pins (JDK, Gradle, AGP, SDK, minSdk 29) are in
[docs/android-build.md](docs/android-build.md). The Java gate is Android lint (`lintDebug`,
`lintRelease` on `tools/app`, warnings as errors) inside `scripts/android-build.sh`; there is **no
Java formatter** and the smoke app is not linted (gap G16).

## 4. Git

- Identity, author and committer: `Thomas Barth <windwerfer@gmail.com>`.
- Every agent commit ends with a blank line and exactly these two lines today:
  ```
  Assisted-by: Claude Opus 5.5 via Claude Code (implementation)
  Assisted-by: Grok (project management and review)
  ```
  The rule `scripts/docs-check.sh` holds every commit to: zero or more lines
  `Assisted-by: <tool> (<role>)` as the last paragraph, each naming a tool from the one list in
  that script, each once; a human commit has none. Name only the tools that helped. No other AI
  trailer (no `Co-Authored-By`, no "Generated with").
- Small commits, one topic each, imperative or "area: what" subject.
- **Never push**, never rewrite history, never force anything, no tags or releases. The owner pushes.
- Non-interactive git (`GIT_PAGER=cat`, `GIT_EDITOR=true`).

## 5. Ask the owner first

Write the question, the options and your recommendation at the top of HANDOFF.md, leave the tree
green, say so in your final message, and stop.

Ask before: any write to a real device; a change to a contract or to decisions.md beyond what the
brief asks; a new dependency or licence question; contacting upstream; any release; spending money;
destructive git; anything the standing rules of [decisions.md](docs/agents/decisions.md)
(2026-12-21) defer to the owner's go, such as moving the upstream pin. Everything else: decide, record the choice in HANDOFF.md, keep going.

## 6. Definition of done (one session)

- [ ] The briefed items, each in its own commit with the identity and trailers of section 4.
- [ ] The gates passed, or the failure is in HANDOFF.md with the exact command and output.
- [ ] HANDOFF.md shows the current state and the exact next step, within its size rule.
- [ ] One devlog entry.
- [ ] `git status` clean except files that are not yours. No push.

## 7. Upstream

Do not contact upstream (bcachefs-tools, or a crate such as linux-keyutils) until the owner asks.
Show up with results, not a proposal.

## 8. Picking work

The brief names the work. Without one: the next unmet goal in [ROADMAP.md](ROADMAP.md), then the
gaps that block it. Briefs cite gap ids (`G3`). Never invent a number: a figure nobody measured is
"not measured". Documents carry no time estimates.

## 9. Code style

[docs/contracts/code-quality.md](docs/contracts/code-quality.md), Rust and the Java glue. Rationale goes in
`docs/`, not in comments.

## 10. Progress documents

| Document | Holds | Size rule |
|---|---|---|
| `HANDOFF.md` | current state only: done, state, exact next step | **at most 60 lines**; history goes to the devlog |
| `docs/agents/devlog.md` | one short entry per session | append-only |
| `docs/agents/decisions.md` | dated owner decisions with reasons, owner entries only | append-only, newest first |
| `docs/agents/choices.md` | dated engineering choices a session made on its own | append-only, newest first |
| `docs/pitfalls.md` | things that broke, with cause and fix | short entries |
| `docs/works.md` | proven facts, each with the command that proves it | only what is proved |
| `docs/gaps.md` | numbered gaps G1... with status | numbers never reused |
| `ROADMAP.md` | goals as checkable gates | no time estimates |
| `docs/contracts/*.md` | normative contracts | **at most about 150 lines each** |

`scripts/docs-check.sh` checks the files, the limits, banned promise phrases and the trailers.
Bookkeeping per session: the HANDOFF top, one devlog entry, and the documents the work changed.
