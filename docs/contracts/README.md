# Contracts

> **Status of all contracts:** draft · **Last updated:** 2026-12-16 · **Target:** bcachefs-tools at 66f0d49

A contract is a promise two parts of this project rely on, written down so that a session cannot
quietly change it. Contracts are normative: code that disagrees with one is a bug, or a reason to
ask the owner for a change; never a reason to edit the contract on the side.

| Contract | What it fixes | Checked by |
|---|---|---|
| [code-quality](code-quality.md) | the no-shortcuts bar, the minimal upstream diff, comments, errors, Java glue rules | review; the code-quality review stage (roadmap goal 4) |
| [block-source](block-source.md) | the backend trait: image file and USB; read-only; error model | host smoke test (goal 2), Android smoke test (goal 3) |
| [jni-boundary](jni-boundary.md) | what crosses between Rust and Java, threading, errors, no panics across | Android smoke test (goal 3): `scripts/android-smoke.sh` |
| [documents-provider](documents-provider.md) | what other apps see; read-only behaviour | `scripts/host-smoke.sh` (the app's image test), `scripts/usb-provider-smoke.sh` on the tablet |
| [test-images](test-images.md) | images are built in files, never on real devices without the owner | review; `scripts/make-test-image.sh` and `scripts/host-smoke.sh` |

## Rules

1. **What a contract requires changes only by an owner decision recorded in
   [decisions.md](../agents/decisions.md)**, dated, with the reason. The contract then gets a row in
   its revision history naming that entry. A worker that needs a change stops and
   reports it; the manager asks the owner. Every such change, and every case where code cannot meet a contract,
   gets a line with the reason in HANDOFF.md's "For the owner" section.
2. **Factual corrections need no decision:** a contract's status, *Checks* lines and file paths may
   be corrected to match the code, with a revision row that says "factual correction"
   (decision 2026-12-16, "decisions and contracts").
3. **Each contract is short:** at most about 150 lines (`scripts/docs-check.sh`). Rationale and
   history go to decisions.md (owner) or [choices.md](../agents/choices.md) (sessions), not into
   the contract.
4. **Every contract names its check.** Where none exists yet, the table above says so; a check that
   is missing when the code arrives is a gap in [gaps.md](../gaps.md).
5. **Status:** *draft* (the owner has not reviewed it; still changes only by rule 1), *frozen*
   (reviewed and fixed), *superseded* (kept for history, names its replacement).
6. **Upstream is the authority** on what it defines. Where a contract restates an upstream fact, it
   names the file and the commit it was read at.
7. **Read-only holds everywhere.** No contract may promise, plan or date write support.

## Revision history

| Date | Decision | Summary |
|---|---|---|
| 2026-12-22 | factual correction; "a manager runs the project" | documents-provider's check named; rule 1: who reports and who asks |
| 2026-12-16 | "decisions and contracts" | Rule 1 widened (the owner hears of every change), rule 2 new (factual corrections); jni-boundary's check named (factual correction) |
| 2026-12-15 | "the contracts, first version" | First version: five contracts, all draft |
