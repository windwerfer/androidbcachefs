#!/bin/bash
# SPDX-License-Identifier: GPL-2.0-only
# The documents gate: required files, size limits, relative links, no promise of write support or
# time estimates, the commit hook, and the trailers of every commit since BASE (by the hook,
# .githooks/commit-msg). Rules: AGENTS.md sections 4 and 10.
# usage: scripts/docs-check.sh
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
cd "$ROOT"

# The first commit held to the trailer rule; older commits are not rewritten.
BASE=393668d
HANDOFF_MAX=60
DOC_MAX=150

REQUIRED=(
  AGENTS.md CLAUDE.md README.md ROADMAP.md HANDOFF.md
  docs/architecture.md docs/agents/manager.md docs/agents/worker.md .githooks/commit-msg
  docs/agents/devlog.md docs/agents/decisions.md docs/agents/choices.md
  docs/pitfalls.md docs/works.md docs/gaps.md docs/probes/seccomp.md
  docs/contracts/README.md docs/contracts/code-quality.md docs/contracts/block-source.md
  docs/contracts/jni-boundary.md docs/contracts/documents-provider.md docs/contracts/test-images.md
  third_party/linux-keyutils/PROVENANCE
)

# Banned in every document: a promise of write support, a time estimate, a private network address
# (the owner's tablet; the repository is public). Case-insensitive ERE,
# searched with line breaks turned into spaces, so a phrase split over two lines is found too.
BANNED=(
  'write[ -]support'
  'support(s|ing)? (for )?writ(e|es|ing)'
  '\bhours\b'
  '\bweeks\b'
  '\b192\.168\.[0-9]+'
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
# A hosted checkout makes no commits, so it needs no hook.
[[ "$(git config core.hooksPath || true)" = .githooks ]] || [[ -n "${CI:-}" ]] ||
  problem "the commit hook is off: run git config core.hooksPath .githooks"

lines() { wc -l < "$1"; }
[[ ! -f HANDOFF.md ]] || [[ "$(lines HANDOFF.md)" -le "$HANDOFF_MAX" ]] ||
  problem "HANDOFF.md has $(lines HANDOFF.md) lines, at most $HANDOFF_MAX"
for f in docs/architecture.md docs/agents/manager.md docs/agents/worker.md docs/contracts/*.md; do
  [[ ! -f "$f" ]] || [[ "$(lines "$f")" -le "$DOC_MAX" ]] || problem "$f has $(lines "$f") lines, at most $DOC_MAX"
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
  while IFS= read -r link; do
    case "$link" in
      '' | \#* | *://* | mailto:*) continue ;;
      *) [[ -e "$(dirname "$f")/${link%%#*}" ]] || problem "$f: broken link: $link" ;;
    esac
  done < <(grep -oE '\]\([^) ]+\)' "$f" | sed -E 's/^\]\((.*)\)$/\1/' || true)
done

while IFS= read -r c; do
  .githooks/commit-msg <(git log -1 --format=%B "$c") || problem "commit $(git log -1 --format='%h %s' "$c")"
done < <(git rev-list "$BASE..HEAD")

[[ "$fail" -eq 0 ]] || exit 1
echo "docs-check: ${#REQUIRED[@]} required files, limits, ${#docs[@]} documents," \
  "$(git rev-list --count "$BASE..HEAD") commits since $BASE: ok"
