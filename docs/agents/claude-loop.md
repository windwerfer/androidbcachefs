# How sessions run here

The manager (Grok) writes a brief, starts a Claude Code session on it and verifies the result; the
owner (Thomas) sets the quota and pushes. Claude implements and never pushes.

## One session

1. **The brief is committed first**, as `prompts/<task>.md`, before the session starts: one task,
   its items, its gates. The session reads it from the tree, so what ran is in git.
2. **The session is started with `scripts/run-gated.sh <task> prompts/<task>.md`**, never with a
   bare `claude` call. It checks the quota before the start, watches it during the session, and on
   a limit stops the session and resumes it for a short wrap-up.
3. **The session** works through the items, commits each one (AGENTS.md section 4), keeps the top of
   HANDOFF.md current, adds one devlog entry, and ends. If it needs a decision only the owner can
   make, it writes `NEED_MANAGER` at the top of HANDOFF.md and stops.
4. **The manager verifies every gate independently**: reruns each gate command of the brief
   itself, reads the commits (identity, both `Assisted-by` lines, paths; `scripts/docs-check.sh`
   checks the trailers, not the identity), checks that nothing was
   pushed and no device was written, and adds the row to *Measured sessions* in
   [ROADMAP.md](../../ROADMAP.md#measured-sessions) from the gated log.
5. **Flakes are recorded, with numbers.** A gate that fails and then passes is written down (which
   gate, how often it ran, what failed, the log). Nobody silently reruns a gate until it passes.

## Quota

Owner decision of 2026-12-15 ([decisions](decisions.md)): this project runs on its own Claude
account and uses up to 70% of the five-hour window and 20% of the weekly quota.

| Rule | Setting for `scripts/run-gated.sh` |
|---|---|
| start only below five_hour 0.60 | `FIVE_START=0.60` (the script's default) |
| stop the session at five_hour 0.65 | `FIVE_STOP=0.65` |
| wrap-up done by five_hour 0.70 | `FIVE_WRAPUP_STOP=0.70` |
| weekly cap 0.20 | `WEEKLY_CAP=0.20` **and** `CAP_UNTIL_EPOCH=<a future unix time>` |

The script applies `WEEKLY_CAP` only while `CAP_UNTIL_EPOCH` is set and in the future; otherwise it
uses 0.40, above this project's cap. The stop and wrap-up defaults (0.80, 0.90) are above it too.
So every run passes all four values, for example:

```
FIVE_START=0.60 FIVE_STOP=0.65 FIVE_WRAPUP_STOP=0.70 \
WEEKLY_CAP=0.20 CAP_UNTIL_EPOCH=$(date -d '+7 days' +%s) \
scripts/run-gated.sh TASK prompts/TASK.md
```

Exit codes: 0 finished; 2 the quota probe failed; 3 weekly cap reached, not started; 4 five-hour
window too high, not started; 5 `NEED_MANAGER`; 6 stopped at a limit and wrapped up; 7 stopped and
the wrap-up failed. The script's header has the full list.

## scripts/run-gated.sh is a copy

`scripts/run-gated.sh` is a copy of winbcachefs's `scripts/run-gated.sh` at commit
`926934a7ab3968373d9523231f83989f9d22f0bc` (2026-12-13, "run-gated: run from a copy; wrap-up asks
for the Assisted-by trailers"); checked byte for byte on 2026-12-15 (`diff` against that commit:
none). It must not diverge silently: sessions do not edit it (AGENTS.md 1.8). A change is either
taken from winbcachefs again, with the new source commit recorded here, or made here by a manager
decision recorded in [decisions.md](decisions.md), with the difference listed here.

Known mismatch with this repository (gap G8, `NEED_MANAGER`): the wrap-up prompt asks for a terse
line in `log/devlog.md` and a new HANDOFF top section with older sections kept. Here the devlog is
[docs/agents/devlog.md](devlog.md) and HANDOFF.md holds the current state only (at most 60 lines).
Until G8 is decided, a wrap-up writes to `docs/agents/devlog.md` and replaces the HANDOFF state
instead of stacking sections; AGENTS.md wins over the prompt.

The script looks for `NEED_MANAGER` in HANDOFF.md up to its first `---` line, and in the session's
result. HANDOFF.md has no such line, so the word anywhere in it pauses the loop.

## What it writes

Under `prompts/<task>.*`: `.json`, `.err`, `.stream.jsonl`, `.stream.offset`, `.usage`,
`.session-id`, and after a stop `.stop-reason` and `.wrapup.*`. All are gitignored; only the brief
`prompts/<task>.md` is committed. Do not print account payloads into logs beyond the two utilization
numbers, a timestamp and the stop reason.

## Device tests

On the owner's Lenovo tablet over adb, never an emulator. The owner plugs it in; the adb server runs
on his host: `export ADB_SERVER_SOCKET=tcp:host.containers.internal:5037`. A session uses it only
when the brief says so.
