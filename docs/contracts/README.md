# Contracts

> **Status of all contracts:** draft · **Last updated:** 2026-12-15 · **Target:** bcachefs-tools at 11c35f7

A contract is a promise two parts of this project rely on, written down so that a session cannot
quietly change it. Contracts are normative: code that disagrees with one is a bug, or a reason to
ask the owner for a change; never a reason to edit the contract on the side.

| Contract | What it fixes | Checked by |
|---|---|---|
| [code-quality](code-quality.md) | the no-shortcuts bar, the minimal upstream diff, comments, errors, Kotlin rules | review; the code-quality review stage (roadmap goal 4) |
| [block-source](block-source.md) | the backend trait: image file and USB; read-only; error model | host smoke test (goal 2), Android smoke test (goal 3) |
| [jni-boundary](jni-boundary.md) | what crosses between Rust and Kotlin, threading, errors, no panics across | not yet: comes with the Android layer |
| [documents-provider](documents-provider.md) | what other apps see; read-only behaviour | not yet: comes with goal 5 |
| [test-images](test-images.md) | images are built in files, never on real devices without the owner | review; `scripts/make-test-image.sh` and `scripts/host-smoke.sh` |

## Rules

1. **A contract changes only by an owner decision recorded in
   [decisions.md](../agents/decisions.md)**, dated, with the reason. The contract then gets a row in
   its revision history naming that entry. A session that needs a change stops and
   proposes it in HANDOFF.md.
2. **Each contract is short:** at most about 150 lines (`scripts/docs-check.sh`). Rationale and
   history go to decisions.md, not into the contract.
3. **Every contract names its check.** Where none exists yet, the table above says so; a check that
   is missing when the code arrives is a gap in [gaps.md](../gaps.md).
4. **Status:** *draft* (the owner has not reviewed it; still changes only by rule 1), *frozen*
   (reviewed and fixed), *superseded* (kept for history, names its replacement).
5. **Upstream is the authority** on what it defines. Where a contract restates an upstream fact, it
   names the file and the commit it was read at.
6. **Read-only holds everywhere.** No contract may promise, plan or date write support.

## Revision history

| Date | Decision | Summary |
|---|---|---|
| 2026-12-15 | "the contracts, first version" | First version: five contracts, all draft |
