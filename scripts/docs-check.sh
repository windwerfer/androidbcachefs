#!/bin/bash
# SPDX-License-Identifier: GPL-2.0-only
# The documents gate: required files, size limits, no promise of write support or time
# estimates, and the Assisted-by trailers of every commit since BASE. Rules: AGENTS.md sections 4
# and 10.
# usage: scripts/docs-check.sh
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
cd "$ROOT"

# The first commit held to the trailer rule; older commits are not rewritten.
BASE=393668d
# The tools an Assisted-by line may name (ERE, whole name): the one list. A commit has zero or more
# such lines, as its last paragraph: `Assisted-by: <tool> (<role>)`, each at most once.
ASSISTED_TOOLS=(
  'Claude (Opus|Sonnet|Haiku|Fable) [0-9]+(\.[0-9]+)* via Claude Code'
  'Grok'
)
ASSISTED_ROLE='\([a-z][a-z ,-]*\)'
HANDOFF_MAX=60
CONTRACT_MAX=150

REQUIRED=(
  AGENTS.md CLAUDE.md README.md ROADMAP.md HANDOFF.md
  docs/agents/devlog.md docs/agents/decisions.md docs/agents/choices.md
  docs/pitfalls.md docs/works.md docs/gaps.md docs/probes/seccomp.md
  docs/contracts/README.md docs/contracts/code-quality.md docs/contracts/block-source.md
  docs/contracts/jni-boundary.md docs/contracts/documents-provider.md docs/contracts/test-images.md
  third_party/linux-keyutils/PROVENANCE
)

# Banned in every document: a promise of write support, a time estimate. Case-insensitive ERE,
# searched with line breaks turned into spaces, so a phrase split over two lines is found too.
BANNED=(
  'write[ -]support'
  'support(s|ing)? (for )?writ(e|es|ing)'
  '\bhours\b'
  '\bweeks\b'
)

# Phrases that state the rule rather than break it: "file<TAB>phrase", fixed text, case-insensitive,
# removed before the search. Each must still be present: a stale entry fails.
ALLOW=(
  $'AGENTS.md\twrite support is "later, not planned"'
  $'docs/agents/decisions.md\twrite support is "later, not planned"'
  $'docs/contracts/README.md\tno contract may promise, plan or date write support'
)

fail=0
problem() { echo "docs-check: $*" >&2; fail=1; }

for f in "${REQUIRED[@]}"; do
  [[ -f "$f" ]] || problem "missing $f"
done
[[ ! -e log/devlog.md ]] || problem "log/devlog.md exists; the one devlog is docs/agents/devlog.md"
[[ "$(cat CLAUDE.md 2>/dev/null)" = "@AGENTS.md" ]] || problem "CLAUDE.md must be the one line @AGENTS.md"

lines() { wc -l < "$1"; }
[[ ! -f HANDOFF.md ]] || [[ "$(lines HANDOFF.md)" -le "$HANDOFF_MAX" ]] ||
  problem "HANDOFF.md has $(lines HANDOFF.md) lines, at most $HANDOFF_MAX"
for f in docs/contracts/*.md; do
  [[ "$(lines "$f")" -le "$CONTRACT_MAX" ]] || problem "$f has $(lines "$f") lines, at most $CONTRACT_MAX"
done

mapfile -t docs < <(git ls-files --cached --others --exclude-standard -- '*.md' |
  grep -vE '^(bcachefs-tools|third_party)/' | sort -u)
for f in "${docs[@]}"; do
  [[ -f "$f" ]] || continue
  text=$(tr '\n' ' ' < "$f" | tr -s ' ')
  text=${text,,}
  for entry in "${ALLOW[@]}"; do
    [[ "${entry%%$'\t'*}" = "$f" ]] || continue
    phrase=${entry#*$'\t'}
    phrase=${phrase,,}
    [[ $text == *"$phrase"* ]] || problem "$f: allow-list phrase no longer present: $phrase"
    text=${text//"$phrase"/}
  done
  for pat in "${BANNED[@]}"; do
    while IFS= read -r hit; do
      [[ -z "$hit" ]] || problem "$f: banned /$pat/: ...$hit..."
    done < <(grep -oiE ".{0,40}$pat.{0,40}" <<< "$text" || true)
  done
done

ASSISTED_RE="^Assisted-by: ($(IFS='|'; echo "${ASSISTED_TOOLS[*]}")) $ASSISTED_ROLE\$"
trailer_problems() {
  local body n
  body=$(git log -1 --format=%B "$1" | sed -e :a -e '/^\n*$/{$d;N;ba' -e '}')
  # A line that is such a trailer (an emoji may lead it), not prose that names one.
  ! grep -qiE '^co-authored-by:|^[^[:alnum:]]*generated with' <<< "$body" || echo "has a Co-Authored-By or Generated-with line"
  n=$(grep -c '^Assisted-by:' <<< "$body" || true)
  [[ "$n" -gt 0 ]] || return 0
  grep '^Assisted-by:' <<< "$body" | grep -vE "$ASSISTED_RE" | sed 's/^/not an allowed tool and role: /' || true
  [[ "$(grep '^Assisted-by:' <<< "$body" | sort | uniq -d)" = "" ]] || echo "repeats an Assisted-by line"
  # The Assisted-by lines are the last paragraph, after a blank line.
  [[ "$(tail -n "$n" <<< "$body" | grep -c '^Assisted-by:')" -eq "$n" ]] &&
    [[ -z "$(tail -n "$((n + 1))" <<< "$body" | head -n 1)" ]] ||
    echo "the Assisted-by lines are not the last paragraph"
}
for c in $(git rev-list "$BASE..HEAD"); do
  while IFS= read -r why; do
    [[ -z "$why" ]] || problem "commit $(git log -1 --format='%h %s' "$c"): $why"
  done < <(trailer_problems "$c")
done

[[ "$fail" -eq 0 ]] || exit 1
echo "docs-check: ${#REQUIRED[@]} required files, limits, ${#docs[@]} documents," \
  "$(git rev-list --count "$BASE..HEAD") commits since $BASE: ok"
