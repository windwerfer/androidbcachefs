# HANDOFF

Current state only, at most 60 lines (AGENTS.md section 10). History is in
[docs/agents/devlog.md](docs/agents/devlog.md).

## State
Goals 1 to 5 are met: a normal app reads a bcachefs USB stick on the owner's tablet and shows it to
other apps, read-only. The project now runs with a manager and workers
([manager.md](docs/agents/manager.md)). Hosted CI, Build and CodeQL succeeded at 21f93bc, the last push.

- **Not run on the tablet since:** the fixes of review-goal5 A and B with the real stick
  (`Provider.release`, symlinks to directories; ROADMAP goal 5).
- **Running:** a worker on step 1 of the stick run below (the replug check).
- **Uncommitted:** nothing.

## Exact next step
Goal 6 is planned: [plan-goal6](docs/agents/plan-goal6.md), accepted. When the owner has answered its
section 8, record the answers in decisions.md and brief S1 (needs Q3), S2 (Q5), S3 (Q4), one at a time.
S4 and later wait for the stick run.

## Then, before any GUI code: one run with the real stick
The owner said yes (decisions.md, 2026-12-22, two entries) and must be present for the stick.
`scripts/usb-provider-smoke.sh --phase both` proves neither fix as it is: it holds no file open over
the unplug, has no replug, and the stick has no symlink to a directory. So, in this order:
1. A worker adds a debug-only check and a `--phase replug` (no force-stop): open a file, read a
   little, unplug, replug; the old descriptor must fail (EIO), a new open of the same id must read
   right, the release must log no error. Files: `ProviderCheck.java`, `DebugImageActivity.java`, the
   script, documents-provider.md *Checks*. The script also asks for the root `abfs-usb-test`; the
   stick's name is `abfs-usb-stick`: fix it. Then a review worker.
2. Agree on a moment with the owner. Install over USB first, then `--no-install`; the stick goes in
   before the script starts. Plan: `scripts/android-build.sh`, then `--phase both` and `replug`.
3. In the same session, G33 with the image `links` (`/var/tmp/abfs/images/links/links.img`, opened
   by `DebugImageActivity`): the owner taps the links in Files. No self-check on it: `links/up` loops.

## Questions to the owner
Plan-goal6 section 8, Q1 to Q9, asked 2026-12-22; the recommendation is (a) each time. Q2 changes the
jni-boundary contract. S8 would also like an exFAT stick to name (read only): a second device, so it needs a yes.

## For the owner: told, no answer needed
- Java growth in goal 5's fixes (no new file): `ProxyRead` keeps a handle and releases it,
  `UsbVolumes.openDevice` +5 lines, debug-only `ProviderCheck` +14.
- Inside a folder another app was given, a link to a folder outside it does not open
  (`SecurityException`), as follows from the decision on links (Q2 = a).
- A move of the upstream pin must redo or drop patch 0010 (G34, android-build.md).
