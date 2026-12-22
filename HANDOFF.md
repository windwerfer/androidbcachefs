# HANDOFF

Current state only, at most 60 lines (AGENTS.md section 10). History is in
[docs/agents/devlog.md](docs/agents/devlog.md).

## State
Goals 1 to 5 are met: a normal app reads a bcachefs USB stick on the owner's tablet and shows it to
other apps, read-only. The project now runs with a manager and workers
([manager.md](docs/agents/manager.md)). Hosted CI, Build and CodeQL succeeded at d95f325, the last push
that was not documents only.

- **Not run on the tablet since:** the fixes of review-goal5 A and B with the real stick
  (`Provider.release`, symlinks to directories; ROADMAP goal 5).
- **Uncommitted:** nothing.

## Exact next step
Plan goal 6, the minimal GUI: a planning worker writes `docs/agents/plan-goal6.md` (parts, small
steps, a gate command for each ROADMAP item, whether naming NTFS, exFAT and partition tables is
small, the dependencies egui brings with their licences, the Java it needs, the owner's questions).
No code before the owner has answered them.

## For the owner
- G34: the lock patch is 0010, the hosted audit ignores nothing now. A pin move must redo or drop
  0010 (android-build.md, *Moving the upstream pin*, step 2).
- Java growth (no new file, E8, session A): `ProxyRead` keeps a handle, `onRelease` calls a new
  native `Provider.release`; `Provider.open` returns `long[]`; `openDocument` releases on failure.
- Java growth (no new file, session F): `UsbVolumes.openDevice` +5 lines (a `finally`),
  debug-only `ProviderCheck` +14 (`remove`).
- Review-goal5 finding 9 (`known` keeps every listed entry) is now tracked as G36 in
  `docs/gaps.md` (owner decision 2026-12-22).
- A tree URI rooted at a directory holding a symlink to a directory elsewhere does not hold the
  target (Q2 = a): tapping the link inside such a tree gets `SecurityException`.
- **Two suppression reasons differ from the brief** (choices.md 2026-12-20, session g5-s10); the
  S7688 one is gone with e1.
- Goal 6's GUI items are recorded as unchecked gates without commands; the "Beside goal 6" G30
  line is no checkbox, as `usbfs.rs` already detaches the kernel's driver. Say if you want it
  otherwise.
- Engine jobs need `ubuntu-26.04` (upstream's `format` refuses 24.04's libblkid).
