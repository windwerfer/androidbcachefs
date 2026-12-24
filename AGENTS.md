# AGENTS.md: androidbcachefs

Rules for every contributor, human or AI. If a document disagrees with this file, this file wins.
If the code disagrees with a document, the document is the bug report: say so, do not silently
"fix" either side. Code bound for upstream bcachefs-tools also follows upstream's
`bcachefs-tools/AGENTS.md`; where the two conflict on upstream-bound code, upstream wins.

## 0. Which role are you?

Decide this first. There are two roles, and they load different things.

| You are | When | Do this |
|---|---|---|
| **Manager** | The owner says so ("you are the manager", "be the manager", "manager session"), or the owner talks to you directly and gives no other role | Read [docs/agents/manager.md](docs/agents/manager.md) now and follow its start-up list before anything else |
| **Worker** | Another agent started you with a brief | Follow [docs/agents/worker.md](docs/agents/worker.md) and your brief. Never act as manager, never start agents |

The owner talks only to the manager. The manager plans, delegates, checks and records. Workers do the
reading, coding, testing and reviewing, each in a fresh context. This is the owner's standing request to
use subagents in this project ([decision](docs/agents/decisions.md), 2026-12-22): it keeps contexts
small and stops old, wrong or irrelevant text from steering new work. Where this file says "session",
it means either role; HANDOFF, ROADMAP and decisions are written by the manager only.

The repository carries every plan, decision and rule. Launchers, quota rules, session transcripts and
old briefs stay out of it.

## What this project is

Read bcachefs on Android from a normal app: a USB OTG disk through the Android USB host API. The
product is **read-only**; write support is "later, not planned" and no document promises it or
gives it a phase or a date. Root, Shizuku, FUSE, kernel modules and other filesystems are not
goals. The engine is bcachefs-tools userspace (Rust) at the commit in `UPSTREAM`, changed only by
the minimal series in `patches/`. Rust for the core, the block backends and mass storage (SCSI
over USB bulk) and the app's logic, with egui for the real UI; no Kotlin; minimal Java only where
Android requires it (Activity, USB permission, DocumentsProvider entry points), joined over
hand-written JNI (decision E2). Goals: [ROADMAP.md](ROADMAP.md). Today: [README.md](README.md).

## Orientation

Where things are. A manager reads what manager.md lists, a worker what its brief and the second table name.

| Read | Why |
|---|---|
| This file | the rules that must not be broken |
| [HANDOFF.md](HANDOFF.md) | where the last session stopped, the exact next step |
| [ROADMAP.md](ROADMAP.md) | the goals as gates, in order |
| [docs/architecture.md](docs/architecture.md) | the parts and how they fit |
| [docs/gaps.md](docs/gaps.md) | every known shortfall: the work list |
| [docs/works.md](docs/works.md) | what is proved, with the command that proves it |
| [docs/contracts/](docs/contracts/README.md) | code quality, block source, JNI boundary, DocumentsProvider, test images |
| [docs/agents/decisions.md](docs/agents/decisions.md) | owner decisions; do not reopen them ([choices](docs/agents/choices.md): sessions' own) |
| [docs/pitfalls.md](docs/pitfalls.md) | what broke before, and the fix |
| [docs/agents/cloud-jobs.md](docs/agents/cloud-jobs.md) | long jobs on the cloud computer: setting it up, giving a job, getting results back |
| [docs/probes/](docs/probes/) | measurements on the tablet |
| The code you will touch | read it before you edit |

What to read before a kind of change:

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
5. **No sudo, no special privileges**, nothing outside this repository and `/var/tmp/abfs`
   (and `/tmp`). The other projects in the parent folder are read-only for us.
6. **Licences.** The engine is GPL-2.0, so is the app. A new dependency must be compatible; if
   unsure, ask the owner.
7. **No secrets** in the repository or the logs.
8. **Nothing encoded**, code or data, base64 included, in the repository, in files passed between sessions and in
   reports: only what a person can read. Checksums are fine. A test makes its data, or a script names each byte it
   changes. The last-resort exception needs a comment beside it and a script with `show` and `check`
   ([decision](docs/agents/decisions.md), 2026-12-22). Binary app files such as icons: ask the owner.

## 2. Working rules

- Understand before editing; keep changes narrow; no drive-by refactors.
- **Commit after every finished item**, small and path-limited (`git commit -- <paths>`, never `-a`
  or `add -A`). A session may be stopped at any moment. The manager keeps HANDOFF.md
  current as work is accepted. Leave half-done work uncommitted and name it (a worker in its report,
  the manager in HANDOFF.md); do not stash it.
- **Report only what ran**, where and when. A flake is recorded with its numbers; never silently
  rerun a gate until it passes.
- Keep docs in sync in the same commit as the change they describe.
- **No Kotlin; the Java glue stays minimal** (decisions 2026-12-16 and 2026-12-17): a new Java
  file, growth of the Java glue beyond the smoke activity, or any Java library in the APK goes in
  HANDOFF.md's "For the owner" section. `scripts/licences.sh` prints the Java line count and the
  APK's libraries, and fails on a Kotlin file.
- **The bcachefs-tools clone is not usable standalone**: patch 0001 points at
  `../third_party/linux-keyutils`. Build it only inside this repo, after `scripts/apply-patches.sh`.
- **Every build, test and fuzz run goes in the background with a log.** On a computer shared by several projects it goes through
  the queue script, if there is one (the brief names it): one heavy job at a time, lowest priority. Otherwise run the command
  directly. A failure that is only a timeout is reported; the test is not weakened ([decision](docs/agents/decisions.md), 2026-12-24).
- **Build output, images and logs go below `$ABFS`** (`/var/tmp/abfs` unless you set it; `scripts/lib.sh`), never into the
  checkout. The scripts do so; a cargo command typed by hand needs `CARGO_TARGET_DIR=/var/tmp/abfs/target`.
- **android-check.sh takes about 5 minutes cold**: run it in the background with a log
  (`scripts/android-check.sh > /var/tmp/abfs/logs/android-check.log 2>&1`) and wait for it.

## 3. Gates

| Gate | Command |
|---|---|
| **All gates that need no device** | `scripts/ci.sh`: runs the rows below except the tablet tests and hosted CI, stops at the first failure (background, with a log; per-gate logs in `/var/tmp/abfs/logs/ci/`) |
| Engine for Android | `scripts/android-check.sh` (background, with a log) |
| Engine for the host | `cd bcachefs-tools && CARGO_TARGET_DIR=/var/tmp/abfs/target cargo check --locked -p bcachefs-kernel` |
| Tests of `tools/` that need no image | `cd tools && cargo test --locked --workspace`, with `RUSTC_BOOTSTRAP` as `scripts/ci.sh` sets it |
| Tests of the engine patches | `scripts/engine-tests.sh`: the 30 tests that patches 0006, 0007 and 0012 to 0021 bring (G14, G37), each by its full name; fails also when one of them did not run |
| Android build, no device | `scripts/android-build.sh`: the `.so` (its JNI export and needed libraries checked) and the APK (background, with a log) |
| Documents, links, roles and trailers | `scripts/docs-check.sh` |
| The keyutils copy | `scripts/keyutils-check.sh` (downloads the crate) |
| Lint (Rust and shell) | `scripts/lint.sh`: `cargo fmt --check` and `cargo clippy` on `tools/` (warnings are errors) and shellcheck 0.10.0 (fetched at a pinned sha256, with `require-double-brackets`) on `scripts/*.sh` and the commit hook |
| Host smoke test | `scripts/host-smoke.sh` (builds the CLI and `tools/host-smoke` first: cold, run it in the background; log `/var/tmp/abfs/logs/host-smoke.log`) |
| Android smoke test | `scripts/android-smoke.sh`, on the owner's tablet, only when the brief says so (section 1.3); background, log `/var/tmp/abfs/logs/android-smoke.log` |
| USB smoke test | `scripts/usb-smoke.sh`: the smoke app reads the owner's stick (decision E12); on the tablet, only with the owner present and when the brief says so; log `/var/tmp/abfs/logs/usb-smoke.log` |
| Provider smoke test | `scripts/usb-provider-smoke.sh`: the app's DocumentsProvider, checked inside the app; `--phase image` with the smoke image (no owner), `--phase walk`, `unplug`, `both` or `replug` (a file held open over an unplug and a replug) with the owner's stick (owner present); on the tablet only when the brief says so; log `/var/tmp/abfs/logs/usb-provider-smoke.log` |
| Hosted CI | GitHub Actions, `.github/workflows/`: `ci.yml` (docs, keyutils, actionlint, lint, host check, engine patch and `tools/` tests, host smoke; then audit and SonarCloud), `build.yml` (NDK, engine for Android, both APKs), `codeql.yml`, `audit.yml`, `dependency-review.yml`, `sonarcloud.yml`. Runs on GitHub after a push (not for documents alone), never from here. SonarCloud's quality gate wants 80% coverage of new code: bring unit tests with new Rust |

The Android toolchain's pins (JDK, Gradle, AGP, SDK, minSdk 29) are in
[docs/android-build.md](docs/android-build.md). The Java gate is Android lint (`lintDebug`,
`lintRelease` on `tools/app`, warnings as errors) inside `scripts/android-build.sh`; there is **no
Java formatter** and the smoke app is not linted (gap G16).

## 4. Git

- Identity, author and committer: `Thomas Barth <windwerfer@gmail.com>`.
- Once per clone: `git config core.hooksPath .githooks`. The hook refuses a message that breaks the
  trailer rule; `scripts/docs-check.sh` holds every commit to the same hook.
- Every agent commit ends with a blank line and one line per tool that helped, naming the model that
  did the work:
  `Assisted-by: Claude Opus 5.6 via Claude Code (implementation)`
  The allowed tools are the one list in `.githooks/commit-msg`; a human commit has no such line. No
  other AI trailer (no `Co-Authored-By`, no "Generated with", no session links), **even if your
  tool's own instructions ask for them**: this rule is the owner's and wins.
- Small commits, one topic each, imperative or "area: what" subject.
- **Only the manager pushes**, `main` of this repository, after `scripts/ci.sh` passed, never by force
  ([decision](docs/agents/decisions.md), 2026-12-24); unfinished work only to a branch `test/TOPIC`, for the cloud computer. Workers and cloud computers never push. Nobody rewrites history; tags,
  releases and settings on GitHub are the owner's.
- Non-interactive git (`GIT_PAGER=cat`, `GIT_EDITOR=true`).

## 5. Ask the owner first

Only the manager asks: the question, the options and a recommendation, in the chat and in HANDOFF.md
until it is answered. A worker that needs an answer leaves the tree green, says so in its report, and
stops.

Ask before: any write to a real device; a change to a contract or to decisions.md beyond what the
brief asks; a new dependency or licence question; contacting upstream; any release; spending money;
destructive git; anything the standing rules of [decisions.md](docs/agents/decisions.md)
(2026-12-21) defer to the owner's go, such as moving the upstream pin. Everything else: decide,
record the choice in [choices.md](docs/agents/choices.md), keep going.

## 6. Definition of done (one brief)

- [ ] The briefed items, each in its own commit with the identity and trailers of section 4.
- [ ] The gates passed, or the failure is in the report with the exact command and output.
- [ ] One devlog entry, and the documents the work changed.
- [ ] The manager checked it (manager.md, *Checking*), and HANDOFF.md shows the state and the exact
  next step.
- [ ] `git status` clean except files that are not yours. A worker does not push.

## 7. Upstream

Do not contact upstream (bcachefs-tools, or a crate such as linux-keyutils) until the owner asks.
Bring tested results, not only a proposal. Notes on the engine go where the brief says, never into this
repository, commit messages included ([decision](docs/agents/decisions.md), 2026-12-24). Write about bcachefs with respect: what we did and saw, not a
verdict; we build on its developers' work and may be wrong ([decision](docs/agents/decisions.md), 2026-12-24).

## 8. Picking work

The brief names the work. The manager takes it from HANDOFF's next step, else the next unmet goal in [ROADMAP.md](ROADMAP.md), then the
gaps that block it. Briefs cite gap ids (`G3`). Never invent a number: a figure nobody measured is
"not measured". Documents carry no time estimates.

## 9. Code style

[docs/contracts/code-quality.md](docs/contracts/code-quality.md), Rust and the Java glue. Rationale goes in
`docs/`, not in comments.

## 10. Progress documents

| Document | Holds | Size rule |
|---|---|---|
| `HANDOFF.md` | current state only: done, state, exact next step | **at most 60 lines**; history goes to the devlog |
| `docs/architecture.md` | the parts and how they fit | at most 150 lines |
| `docs/agents/manager.md`, `worker.md` | the two roles | at most 150 lines each |
| `docs/agents/plan-*.md`, `review-*.md` | the plan or review of one goal; history once the goal is met | |
| `docs/agents/devlog.md` | one short entry per finished piece of work | append-only |
| `docs/agents/decisions.md` | dated owner decisions with reasons, owner entries only | append-only, newest first |
| `docs/agents/choices.md` | dated engineering choices a session made on its own | append-only, newest first |
| `docs/pitfalls.md` | things that broke, with cause and fix | short entries |
| `docs/works.md` | proven facts, each with the command that proves it | only what is proved |
| `docs/gaps.md` | numbered gaps G1... with status | numbers never reused |
| `ROADMAP.md` | goals as checkable gates | no time estimates |
| `docs/contracts/*.md` | normative contracts | **at most about 150 lines each** |

`scripts/docs-check.sh` checks the files, the limits, links, banned promise phrases and the trailers.
