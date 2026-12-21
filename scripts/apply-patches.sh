#!/bin/bash
# SPDX-License-Identifier: GPL-2.0-only
# Build bcachefs-tools/ = pinned upstream (UPSTREAM) + patches/*.patch.
# Clones the pinned SHA if bcachefs-tools/ is missing. Refuses a clone with
# changes that are not in patches/.
# usage: scripts/apply-patches.sh
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
[[ $# -eq 0 ]] || { echo "usage: scripts/apply-patches.sh" >&2; exit 2; }
# shellcheck source=scripts/lib.sh
. "$ROOT/scripts/lib.sh"
export GIT_PAGER=cat GIT_EDITOR=true
cd "$ROOT"

SHA=$(upstream_field sha)
URL=$(upstream_field url)
DIR=bcachefs-tools

[[ -d "$DIR/.git" ]] || {
  [[ ! -e "$DIR" ]] || { echo "apply-patches: $DIR exists but is not a git clone" >&2; exit 1; }
  git init -q "$DIR"
  git -C "$DIR" remote add origin "$URL"
}
git -C "$DIR" cat-file -e "$SHA^{commit}" 2>/dev/null ||
  git -C "$DIR" fetch -q --depth 1 origin "$SHA" || git -C "$DIR" fetch -q origin
git -C "$DIR" rev-parse -q --verify HEAD >/dev/null || git -C "$DIR" checkout -q --detach "$SHA"

if [[ -n "$(git -C "$DIR" status --porcelain)" ]]; then
  echo "apply-patches: $DIR has uncommitted changes; export or discard them first" >&2
  exit 1
fi

shopt -s nullglob
PATCHES=(patches/*.patch)

if [[ "$(git -C "$DIR" rev-parse HEAD)" != "$SHA" ]]; then
  series=$(mktemp -d)
  trap 'rm -rf "$series"' EXIT
  if git -C "$DIR" merge-base --is-ancestor "$SHA" HEAD &&
    format_series "$SHA" "$series" && diff -rq "$series" patches >/dev/null; then
    echo "apply-patches: $DIR already has the ${#PATCHES[@]} patch(es) on $SHA"
    exit 0
  fi
  echo "apply-patches: $DIR differs from UPSTREAM + patches/; run scripts/export-patches.sh, or remove $DIR to rebuild it" >&2
  exit 1
fi

[[ ${#PATCHES[@]} -gt 0 ]] || { echo "apply-patches: no patches; $DIR is plain upstream at $SHA"; exit 0; }

export_identity
git -C "$DIR" checkout -q -B android
if ! git -C "$DIR" am --quiet "${PATCHES[@]/#/$ROOT/}"; then
  git -C "$DIR" am --abort || true
  echo "apply-patches: patches do not apply to $SHA" >&2
  exit 1
fi
echo "apply-patches: ${#PATCHES[@]} patch(es) applied on $SHA (branch android)"
