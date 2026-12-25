#!/bin/bash
# SPDX-License-Identifier: GPL-2.0-only
# Compare tools/unicode-general-category with the crates.io crate of that name, for every character: the
# one question epaint asks, "is this a combining mark", must have the same answer, but for characters that
# the original's older Unicode does not know. Run it when the version of egui or of unicode-properties
# changes. The original (Apache-2.0 only) is a dependency of the comparison alone, in a scratch
# project below $ABFS; the first run downloads it.
# usage: scripts/egui-helper-check.sh
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
# shellcheck source=scripts/lib.sh
. "$ROOT/scripts/lib.sh"

[[ $# -eq 0 ]] || { echo "usage: scripts/egui-helper-check.sh" >&2; exit 2; }
# The version our stand-in replaces, and the one of unicode-properties that the app is built with.
ORIGINAL=1.1.0
PROPERTIES=$(grep -A1 '^name = "unicode-properties"$' "$ROOT/tools/Cargo.lock" | sed -n 's/^version = "\(.*\)"$/\1/p')
[[ -n "$PROPERTIES" ]] || { echo "egui-helper-check: no unicode-properties in tools/Cargo.lock" >&2; exit 1; }

DIR=$(scratch_dir DIR "$ABFS/egui-helper-check")
rm -rf "$DIR"
mkdir -p "$DIR/src"
cat > "$DIR/Cargo.toml" <<EOF
[package]
name = "egui-helper-check"
version = "0.0.0"
edition = "2024"
publish = false
[workspace]
[dependencies]
ours = { path = "$ROOT/tools/unicode-general-category", package = "unicode-general-category" }
original = { version = "=$ORIGINAL", package = "unicode-general-category" }
unicode-properties = { version = "=$PROPERTIES", default-features = false }
EOF
cat > "$DIR/src/main.rs" <<'EOF'
fn main() {
    let (mut marks, mut newer, mut wrong) = (0, 0, 0);
    for c in '\0'..=char::MAX {
        use original::GeneralCategory as O;
        use ours::GeneralCategory as S;
        let was = original::get_general_category(c);
        let theirs = matches!(was, O::NonspacingMark | O::SpacingMark | O::EnclosingMark);
        let is = ours::get_general_category(c);
        let ours = matches!(is, S::NonspacingMark | S::SpacingMark | S::EnclosingMark);
        marks += u32::from(ours);
        if ours != theirs && matches!(was, O::Unassigned) {
            newer += 1;
        } else if ours != theirs {
            wrong += 1;
            println!("U+{:04X}: the original says {was:?}, ours {is:?}", u32::from(c));
        }
    }
    println!("{marks} combining marks, {newer} of them not in the original's Unicode, {wrong} other differences");
    std::process::exit(i32::from(wrong != 0));
}
EOF
CARGO_TARGET_DIR=$DIR/target cargo run --quiet --manifest-path "$DIR/Cargo.toml" ||
  { echo "egui-helper-check: FAIL: the two differ, or the comparison did not build" >&2; exit 1; }
echo "egui-helper-check: ok: unicode-properties $PROPERTIES against unicode-general-category $ORIGINAL"
