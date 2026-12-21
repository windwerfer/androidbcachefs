#!/bin/bash
# SPDX-License-Identifier: GPL-2.0-only
# Check third_party/linux-keyutils against a fresh download of the crate: after the
# differences PROVENANCE lists, only src/errors.rs may differ, and only by bionic's errno.
# usage: scripts/keyutils-check.sh
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
[[ $# -eq 0 ]] || { echo "usage: scripts/keyutils-check.sh" >&2; exit 2; }
COPY=$ROOT/third_party/linux-keyutils
VERSION=0.2.6
URL=https://static.crates.io/crates/linux-keyutils/linux-keyutils-$VERSION.crate
SHA256=c4d249d0a1e4ca042bc7e1689de82ce7b9756cbea5e75a079e5b3093932816d7

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
curl --proto '=https' -sSfL -o "$tmp/crate" "$URL"
echo "$SHA256  $tmp/crate" | sha256sum -c --quiet
mkdir "$tmp/src"
tar -xzf "$tmp/crate" -C "$tmp/src"
crate=$tmp/src/linux-keyutils-$VERSION
mv "$crate/Cargo.toml.orig" "$crate/Cargo.toml"
rm -rf "$crate/.cargo_vcs_info.json" "$crate/.github" "$crate/.gitignore" "$crate/.gitmodules" \
  "$crate/Cargo.lock" "$crate/tarpaulin.toml"

differ=$(diff -rq -x PROVENANCE "$crate" "$COPY" || true)
expected="Files $crate/src/errors.rs and $COPY/src/errors.rs differ"
if [[ "$differ" != "$expected" ]]; then
  echo "keyutils-check: the copy differs from the crate in more than src/errors.rs:" >&2
  printf '%s\n' "$differ" >&2
  exit 1
fi

# The change in src/errors.rs is bionic's errno and nothing else (PROVENANCE). diff writes
# "> " for an added empty line; trailing blanks are dropped so the text below has none.
change=$(diff "$crate/src/errors.rs" "$COPY/src/errors.rs" | sed 's/ *$//' || true)
expected_change=$(cat <<'EOF'
87c87,92
<         match unsafe { *libc::__errno_location() } {
---
>         #[cfg(not(target_os = "android"))]
>         use libc::__errno_location as errno_location;
>         #[cfg(target_os = "android")]
>         use libc::__errno as errno_location;
>
>         match unsafe { *errno_location() } {
EOF
)
if [[ "$change" != "$expected_change" ]]; then
  echo "keyutils-check: src/errors.rs differs from the crate by more than bionic's errno:" >&2
  printf '%s\n' "$change" >&2
  exit 1
fi
echo "keyutils-check: third_party/linux-keyutils is $VERSION with only bionic's errno in src/errors.rs changed"
