#!/bin/bash
# SPDX-License-Identifier: GPL-2.0-only
# The upstream canary (ROADMAP, before goal 5; docs/gaps.md G9): does patches/ still apply to
# upstream's newest commit, and does the result still build and read the smoke image? Works on a
# scratch copy only, never on this checkout: $CANARY/repo is the committed tree of this repository
# (git archive HEAD), $CANARY/repo/bcachefs-tools a fresh clone of upstream's HEAD. In it, as the
# "moving the pin" procedure in docs/android-build.md does by hand:
#   1. git am -3 each patch of patches/ on upstream's HEAD; the first that does not apply is named,
#      with the files it conflicts in, and the canary stops there;
#   2. UPSTREAM moved to that HEAD, patches/ re-exported (scripts/export-patches.sh), the lockfile
#      of tools/ updated as cargo needs; what changed is shown;
#   3. scripts/tools-sync.sh, scripts/android-check.sh and scripts/host-smoke.sh, with their own
#      ABFS ($CANARY/abfs) and cargo target ($CANARY/target).
# Network: fetches upstream (UPSTREAM's url) and, for tools/, crates. Cold, step 3 builds the
# engine and the CLI from nothing: run it in the background with a log.
# Exit 0: everything applies, builds and passes. Exit 1: the canary found a break (the summary
# says which step); this is a warning about upstream, not a failure of this tree.
# usage: scripts/upstream-canary.sh
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
# shellcheck source=scripts/lib.sh
. "$ROOT/scripts/lib.sh"
export GIT_PAGER=cat GIT_EDITOR=true

[ $# -eq 0 ] || { echo "usage: scripts/upstream-canary.sh" >&2; exit 2; }
[ -f "$ABFS/env.sh" ] || { echo "upstream-canary: no $ABFS/env.sh: run scripts/android-ndk.sh" >&2; exit 1; }

CANARY=${CANARY:-$ABFS/canary}
case "$CANARY" in
  "$ABFS"/?*|/tmp/?*) ;;
  *) echo "upstream-canary: CANARY must be below $ABFS or /tmp, not $CANARY" >&2; exit 2 ;;
esac
COPY=$CANARY/repo
CLONE=$COPY/bcachefs-tools
LOGS=$CANARY/logs
PIN=$(upstream_field sha)
PIN_DATE=$(upstream_field date)
URL=$(upstream_field url)

rm -rf "$CANARY"
mkdir -p "$COPY" "$LOGS" "$CANARY/abfs"
git -C "$ROOT" archive HEAD | tar -x -C "$COPY"
echo "upstream-canary: $(date -u +%FT%TZ), this tree at $(git -C "$ROOT" rev-parse --short HEAD), pin ${PIN:0:7}"

# Upstream's HEAD, with history back to the pin's date for the count, and the pin itself (from
# the local clone when it has it) for git am -3's merge base.
git init -q "$CLONE"
git -C "$CLONE" fetch -q --shallow-since="$PIN_DATE" "$URL" HEAD
HEAD_SHA=$(git -C "$CLONE" rev-parse FETCH_HEAD)
git -C "$CLONE" fetch -q "$ROOT/bcachefs-tools" "$PIN" 2>/dev/null || git -C "$CLONE" fetch -q --depth 1 "$URL" "$PIN"
ahead=$(git -C "$CLONE" rev-list --count "$PIN..$HEAD_SHA" 2>/dev/null || echo "an unknown number of")
echo "upstream-canary: upstream HEAD ${HEAD_SHA:0:7} ($(git -C "$CLONE" log -1 --format=%cs "$HEAD_SHA")), $ahead commits after the pin"

summary=()
finish() {
  printf 'upstream-canary: %s\n' "${summary[@]}"
  if [ "$1" -ne 0 ]; then
    echo "upstream-canary: WARN: upstream ${HEAD_SHA:0:7} breaks the series or the build (logs in $LOGS)"
  else
    echo "upstream-canary: ok: upstream ${HEAD_SHA:0:7} takes the series, builds and reads the image"
  fi
  exit "$1"
}

# 1. The series, patch by patch, with three-way merges.
export_identity
git -C "$CLONE" checkout -q -b android "$HEAD_SHA"
shopt -s nullglob
for patch in "$ROOT"/patches/*.patch; do
  name=$(basename "$patch")
  if git -C "$CLONE" am -q -3 "$patch" > "$LOGS/am-$name.log" 2>&1; then
    summary+=("applies: $name")
  else
    conflicts=$(git -C "$CLONE" diff --name-only --diff-filter=U | tr '\n' ' ')
    git -C "$CLONE" am --abort
    summary+=("CONFLICT: $name does not apply to ${HEAD_SHA:0:7} (files: ${conflicts:-see log}; log $LOGS/am-$name.log)")
    finish 1
  fi
done

# 2. The pin moved in the copy: UPSTREAM, the series as git now writes it, tools/'s lockfile.
sed -i -e "s/^sha=.*/sha=$HEAD_SHA/" -e "s/^short=.*/short=${HEAD_SHA:0:7}/" \
  -e "s/^date=.*/date=$(git -C "$CLONE" log -1 --format=%cs "$HEAD_SHA")/" "$COPY/UPSTREAM"
"$COPY/scripts/export-patches.sh" > "$LOGS/export-patches.log" 2>&1
changed=$(diff -rq "$ROOT/patches" "$COPY/patches" | wc -l)
summary+=("series re-exported on ${HEAD_SHA:0:7}: $changed patch file(s) differ in text from patches/")
(cd "$COPY/tools" && cargo metadata --format-version 1 > /dev/null 2> "$LOGS/tools-lock.log")
if diff -q "$ROOT/tools/Cargo.lock" "$COPY/tools/Cargo.lock" > /dev/null; then
  summary+=("tools/Cargo.lock: unchanged")
else
  diff -u "$ROOT/tools/Cargo.lock" "$COPY/tools/Cargo.lock" > "$LOGS/tools-lock.diff" || true
  summary+=("tools/Cargo.lock: cargo updated it (diff $LOGS/tools-lock.diff)")
fi

# 3. The gates, in the copy, with its own ABFS and target directory.
{ cat "$ABFS/env.sh"; echo "export CARGO_TARGET_DIR=$CANARY/target"; } > "$CANARY/abfs/env.sh"
ln -s "$ABFS/dl" "$CANARY/abfs/dl"
status=0
for gate in tools-sync android-check host-smoke; do
  if ABFS=$CANARY/abfs CARGO_TARGET_DIR=$CANARY/target "$COPY/scripts/$gate.sh" > "$LOGS/$gate.log" 2>&1; then
    summary+=("ok: $gate")
  else
    summary+=("FAIL: $gate (log $LOGS/$gate.log)")
    status=1
    break
  fi
done
finish "$status"
