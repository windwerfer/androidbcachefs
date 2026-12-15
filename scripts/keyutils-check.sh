#!/bin/bash
# SPDX-License-Identifier: GPL-2.0
# Check third_party/linux-keyutils against a fresh download of the crate: after the
# differences PROVENANCE lists, only src/errors.rs may differ.
# usage: scripts/keyutils-check.sh
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
COPY=$ROOT/third_party/linux-keyutils
URL=https://static.crates.io/crates/linux-keyutils/linux-keyutils-0.2.5.crate
SHA256=83270a18e9f90d0707c41e9f35efada77b64c0e6f3f1810e71c8368a864d5590
APACHE_BLOB=d645695673349e3947e8e5ae42332d0ac3164cd7
MIT_BLOB=276e6cc678e7842c9db2564357d01b96333546c5

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
curl -sSfL -o "$tmp/crate" "$URL"
echo "$SHA256  $tmp/crate" | sha256sum -c --quiet
mkdir "$tmp/src"
tar -xzf "$tmp/crate" -C "$tmp/src"
crate=$tmp/src/linux-keyutils-0.2.5
mv "$crate/Cargo.toml.orig" "$crate/Cargo.toml"
rm -rf "$crate/.cargo_vcs_info.json" "$crate/.github" "$crate/.gitignore" "$crate/.gitmodules" \
  "$crate/Cargo.lock" "$crate/tarpaulin.toml"

[ "$(git hash-object "$COPY/LICENSE-APACHE")" = "$APACHE_BLOB" ] || { echo "keyutils-check: LICENSE-APACHE changed" >&2; exit 1; }
[ "$(git hash-object "$COPY/LICENSE-MIT")" = "$MIT_BLOB" ] || { echo "keyutils-check: LICENSE-MIT changed" >&2; exit 1; }

differ=$(diff -rq -x LICENSE-APACHE -x LICENSE-MIT -x PROVENANCE "$crate" "$COPY" || true)
expected="Files $crate/src/errors.rs and $COPY/src/errors.rs differ"
if [ "$differ" != "$expected" ]; then
  echo "keyutils-check: the copy differs from the crate in more than src/errors.rs:" >&2
  printf '%s\n' "$differ" >&2
  exit 1
fi
echo "keyutils-check: third_party/linux-keyutils is 0.2.5 with only src/errors.rs changed"
