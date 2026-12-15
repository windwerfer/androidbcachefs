#!/bin/bash
# SPDX-License-Identifier: GPL-2.0
# The documents gate: required files, size limits, no promise of write support or time
# estimates, and both Assisted-by trailers on every commit since BASE. Rules: AGENTS.md section 10.
# usage: scripts/docs-check.sh
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
cd "$ROOT"

# The structure-1 brief; commits before it (e779394, 4dfe11c) carry one trailer and are not rewritten.
BASE=393668d
TRAILER_CLAUDE='Assisted-by: Claude Opus 5.5 via Claude Code (implementation)'
TRAILER_GROK='Assisted-by: Grok (project management and review)'
HANDOFF_MAX=60
CONTRACT_MAX=150

REQUIRED=(
  AGENTS.md CLAUDE.md README.md ROADMAP.md HANDOFF.md
  docs/agents/devlog.md docs/agents/decisions.md docs/agents/claude-loop.md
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
  [ -f "$f" ] || problem "missing $f"
done
[ ! -e log/devlog.md ] || problem "log/devlog.md exists; the one devlog is docs/agents/devlog.md"
[ "$(cat CLAUDE.md 2>/dev/null)" = "@AGENTS.md" ] || problem "CLAUDE.md must be the one line @AGENTS.md"

lines() { wc -l < "$1"; }
[ ! -f HANDOFF.md ] || [ "$(lines HANDOFF.md)" -le "$HANDOFF_MAX" ] ||
  problem "HANDOFF.md has $(lines HANDOFF.md) lines, at most $HANDOFF_MAX"
for f in docs/contracts/*.md; do
  [ "$(lines "$f")" -le "$CONTRACT_MAX" ] || problem "$f has $(lines "$f") lines, at most $CONTRACT_MAX"
done

mapfile -t docs < <(git ls-files --cached --others --exclude-standard -- '*.md' |
  grep -vE '^(prompts|bcachefs-tools|third_party)/' | sort -u)
for f in "${docs[@]}"; do
  [ -f "$f" ] || continue
  text=$(tr '\n' ' ' < "$f" | tr -s ' ')
  text=${text,,}
  for entry in "${ALLOW[@]}"; do
    [ "${entry%%$'\t'*}" = "$f" ] || continue
    phrase=${entry#*$'\t'}
    phrase=${phrase,,}
    [[ $text == *"$phrase"* ]] || problem "$f: allow-list phrase no longer present: $phrase"
    text=${text//"$phrase"/}
  done
  for pat in "${BANNED[@]}"; do
    while IFS= read -r hit; do
      [ -z "$hit" ] || problem "$f: banned /$pat/: ...$hit..."
    done < <(grep -oiE ".{0,40}$pat.{0,40}" <<< "$text" || true)
  done
done

trailer_problems() {
  local body
  body=$(git log -1 --format=%B "$1" | sed -e :a -e '/^\n*$/{$d;N;ba' -e '}')
  [ "$(tail -n 3 <<< "$body")" = $'\n'"$TRAILER_CLAUDE"$'\n'"$TRAILER_GROK" ] ||
    echo "does not end with a blank line and the two Assisted-by trailers"
  local n
  n=$(grep -c '^Assisted-by:' <<< "$body" || true)
  [ "$n" -eq 2 ] || echo "has $n Assisted-by lines, not 2"
  ! grep -qiE '^co-authored-by:|generated with' <<< "$body" || echo "has a Co-Authored-By or Generated-with line"
}
for c in $(git rev-list "$BASE..HEAD"); do
  while IFS= read -r why; do
    [ -z "$why" ] || problem "commit $(git log -1 --format='%h %s' "$c"): $why"
  done < <(trailer_problems "$c")
done

[ "$fail" -eq 0 ] || exit 1
echo "docs-check: ${#REQUIRED[@]} required files, limits, ${#docs[@]} documents," \
  "$(git rev-list --count "$BASE..HEAD") commits since $BASE: ok"
