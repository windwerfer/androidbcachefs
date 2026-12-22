#!/bin/bash
# SPDX-License-Identifier: GPL-2.0-only
# The lint gate: rustfmt (`cargo fmt --check`, tools/rustfmt.toml) and clippy on the tools/
# workspace (every target, warnings are errors; abfs-app once more with its feature debug-image),
# and shellcheck on scripts/*.sh and the commit hook (also its optional require-double-brackets:
# tests use [[ ]]).
# The shellcheck binary (GPL-3.0, a development tool, never shipped) is downloaded once at a
# pinned sha256 into $ABFS/toolchain, for Linux x86_64 only.
# usage: scripts/lint.sh
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
# shellcheck source=scripts/lib.sh
. "$ROOT/scripts/lib.sh"

[[ $# -eq 0 ]] || { echo "usage: scripts/lint.sh" >&2; exit 2; }
need_linux_x86_64

SHELLCHECK_VERSION=v0.10.0
SHELLCHECK_DIR=$ABFS/toolchain/shellcheck-$SHELLCHECK_VERSION
fetch "https://github.com/koalaman/shellcheck/releases/download/$SHELLCHECK_VERSION/shellcheck-$SHELLCHECK_VERSION.linux.x86_64.tar.xz" \
  6c881ab0698e4e6ea235245f22832860544f17ba386442fe7e9d629f8cbedf87 "$SHELLCHECK_DIR" 1

print_toolchain lint "$ROOT/tools"
echo "lint: $(cd "$ROOT/tools" && cargo fmt --version), $(cd "$ROOT/tools" && cargo clippy -V), shellcheck $("$SHELLCHECK_DIR/shellcheck" -V | sed -n 's/^version: //p')"

(cd "$ROOT/tools" && cargo fmt --check)
echo "lint: ok: rustfmt on tools/"

export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-$ABFS/target}
(cd "$ROOT/tools" && RUSTC_BOOTSTRAP=$ENGINE_RUSTC_BOOTSTRAP cargo clippy --locked --workspace --all-targets --quiet -- -D warnings)
# The debug build's JNI call (decision E11) is behind a feature the workspace run leaves off.
(cd "$ROOT/tools" && RUSTC_BOOTSTRAP=$ENGINE_RUSTC_BOOTSTRAP cargo clippy --locked -p abfs-app --features debug-image --all-targets --quiet -- -D warnings)
echo "lint: ok: clippy on tools/ (and abfs-app with debug-image)"

cd "$ROOT"
scripts=(scripts/*.sh .githooks/commit-msg)
"$SHELLCHECK_DIR/shellcheck" -x --enable=require-double-brackets "${scripts[@]}"
echo "lint: ok: shellcheck on ${#scripts[@]} scripts"
