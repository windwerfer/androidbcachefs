#!/bin/bash
# SPDX-License-Identifier: GPL-2.0-only
# The gate: the engine crate type-checks for aarch64-linux-android.
# usage: scripts/android-check.sh [cargo check options]
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
# shellcheck source=scripts/android-env.sh
. "$ROOT/scripts/android-env.sh"
# shellcheck source=scripts/lib.sh
. "$ROOT/scripts/lib.sh"

"$ROOT/scripts/android-deps.sh"
"$ROOT/scripts/apply-patches.sh"
"$ROOT/scripts/tools-sync.sh"
print_toolchain android-check "$ROOT/bcachefs-tools"
cd "$ROOT/bcachefs-tools"
cargo check --locked --target aarch64-linux-android -p bcachefs-kernel "$@"
