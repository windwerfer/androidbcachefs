#!/bin/bash
# SPDX-License-Identifier: GPL-2.0-only
# Every gate of AGENTS.md section 3 that needs no device, in this container, one after another.
# At the end it prints the APK's Java libraries and the Java glue's size, and fails if a crate's
# licence does not fit or a Kotlin file is in the repository (scripts/licences.sh).
# Each gate's output goes to $LOG_DIR/NAME.log; the first failure stops the run with that gate's
# exit status and the end of its log. The Android smoke test is not run (it needs the tablet).
# Cold, the run takes as long as android-check.sh and host-smoke.sh together: run it in the
# background with a log.
# usage: scripts/ci.sh
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
[[ $# -eq 0 ]] || { echo "usage: scripts/ci.sh" >&2; exit 2; }
"$ROOT/scripts/android-ndk.sh"
# shellcheck source=scripts/android-env.sh
. "$ROOT/scripts/android-env.sh"
LOG_DIR=${LOG_DIR:-$ABFS/logs/ci}
TAIL_LINES=30

host_check() {
  cd "$ROOT/bcachefs-tools" && cargo check --locked -p bcachefs-kernel
}
# The tests of tools/ that need no image, as hosted CI runs them; host-smoke runs the others.
tools_tests() {
  cd "$ROOT/tools" && RUSTC_BOOTSTRAP=$ENGINE_RUSTC_BOOTSTRAP cargo test --locked --workspace
}

# NAME COMMAND...: in the order they run. android-check applies patches/, which host-check,
# tools-tests, engine-tests and lint need.
GATES=(
  "docs-check $ROOT/scripts/docs-check.sh"
  "keyutils-check $ROOT/scripts/keyutils-check.sh"
  "android-check $ROOT/scripts/android-check.sh"
  "android-build $ROOT/scripts/android-build.sh"
  "host-check host_check"
  "tools-tests tools_tests"
  "engine-tests $ROOT/scripts/engine-tests.sh"
  "lint $ROOT/scripts/lint.sh"
  "host-smoke $ROOT/scripts/host-smoke.sh"
)

mkdir -p "$LOG_DIR"
echo "ci: $(date -u +%FT%TZ), $(git -C "$ROOT" rev-parse --short HEAD), logs in $LOG_DIR"
for gate in "${GATES[@]}"; do
  read -r name cmd <<< "$gate"
  log=$LOG_DIR/$name.log
  start=$SECONDS
  status=0
  # shellcheck disable=SC2086 # cmd is a word list on purpose
  ( $cmd ) > "$log" 2>&1 || status=$?
  if [[ "$status" -ne 0 ]]; then
    tail -n "$TAIL_LINES" "$log" | sed 's/^/  /'
    echo "ci: FAIL: $name: exit $status after $((SECONDS - start)) s (log $log)"
    exit "$status"
  fi
  echo "ci: ok: $name ($((SECONDS - start)) s)"
done
# For the owner (AGENTS.md section 2): what the APK carries besides our code. It fails on a crate whose
# licence does not fit and on a Kotlin file.
log=$LOG_DIR/licences.log
status=0
"$ROOT/scripts/licences.sh" > "$log" 2>&1 || status=$?
if [[ "$status" -ne 0 ]]; then
  tail -n "$TAIL_LINES" "$log" | sed 's/^/  /'
  echo "ci: FAIL: licences: exit $status (log $log)"
  exit "$status"
fi
sed -n '/^## Java libraries/,$p' "$log" | sed 's/^/ci: /'
echo "ci: passed: ${#GATES[@]} gates, and the licences"
