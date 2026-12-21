#!/bin/bash
# SPDX-License-Identifier: GPL-2.0-only
# Export the commits of bcachefs-tools/ above the pinned SHA into patches/.
# Replaces the old series.
# usage: scripts/export-patches.sh
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
[[ $# -eq 0 ]] || { echo "usage: scripts/export-patches.sh" >&2; exit 2; }
# shellcheck source=scripts/lib.sh
. "$ROOT/scripts/lib.sh"
export GIT_PAGER=cat
cd "$ROOT"

SHA=$(upstream_field sha)
DIR=bcachefs-tools
[[ -d "$DIR/.git" ]] || { echo "export-patches: $DIR is not a git clone" >&2; exit 1; }
[[ -z "$(git -C "$DIR" status --porcelain)" ]] || { echo "export-patches: $DIR is dirty; commit first" >&2; exit 1; }
git -C "$DIR" merge-base --is-ancestor "$SHA" HEAD || { echo "export-patches: HEAD is not on the pin $SHA" >&2; exit 1; }

# The new series is made in full first, so a failure leaves patches/ as it was.
series=$(mktemp -d)
trap 'rm -rf "$series"' EXIT
format_series "$SHA" "$series"
shopt -s nullglob
new=("$series"/*.patch)
mkdir -p patches
rm -f patches/*.patch
[[ ${#new[@]} -eq 0 ]] || mv "${new[@]}" patches/
echo "export-patches: $(git -C "$DIR" rev-list --count "$SHA..HEAD") patch(es) in patches/"
