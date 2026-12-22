#!/bin/bash
# SPDX-License-Identifier: GPL-2.0-only
# Run the engine's own tests that came with the fixes in patches 0011 to 0019 (docs/gaps.md G37),
# for the host, so that a later change cannot undo a fix unnoticed. A cargo filter that matches
# nothing passes, so every test is named in full and as many must pass as are named: one that was
# removed, renamed or set to be ignored fails the gate.
# Needs bcachefs-tools/ applied (scripts/apply-patches.sh). The tests keep their images in $TMPDIR.
# usage: scripts/engine-tests.sh
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
[[ $# -eq 0 ]] || { echo "usage: scripts/engine-tests.sh" >&2; exit 2; }
# shellcheck source=scripts/lib.sh
. "$ROOT/scripts/lib.sh"
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-$ABFS/target}
# For the tests of one crate, without the build: some of the bugs hang.
TIMEOUT_S=600

KERNEL_TESTS=(
  sb::io::tests::section_past_the_end
  sb::members::tests::member_first_bucket_past_nbuckets
)
CLI_TESTS=(
  wrappers::fs::tests::unclean_image_opens
  wrappers::fs::tests::journal_keys_of_no_btree
  wrappers::fs::tests::journal_root_of_no_btree
  wrappers::fs::tests::journal_dev_usage_partial
  wrappers::fs::tests::journal_no_flush_entry_validated
  wrappers::fs::tests::root_without_a_key
  wrappers::fs::tests::root_not_a_node_pointer
  wrappers::fs::tests::root_with_a_fake_roots_seq
  wrappers::fs::tests::root_of_another_btrees_node
)

out=$(mktemp)
trap 'rm -f "$out"' EXIT
cd "$ROOT/bcachefs-tools"

# run_tests "CARGO_OPTION..." NAME...: exactly the tests NAME of the crate the options choose.
run_tests() {
  local crate status=0 passed
  read -ra crate <<< "$1"
  shift
  cargo test --locked "${crate[@]}" --no-run
  timeout "$TIMEOUT_S" cargo test --locked "${crate[@]}" -- --exact "$@" 2>&1 | tee "$out" || status=$?
  if [[ "$status" -eq 124 ]]; then
    echo "engine-tests: FAIL: ${crate[*]}: not done after $TIMEOUT_S s" >&2
    exit 1
  elif [[ "$status" -ne 0 ]]; then
    echo "engine-tests: FAIL: ${crate[*]}: exit $status" >&2
    exit 1
  fi
  passed=$(sed -n 's/^test result: ok\. \([0-9]*\) passed;.*/\1/p' "$out")
  if [[ "$passed" != "$#" ]]; then
    echo "engine-tests: FAIL: ${crate[*]}: ${passed:-0} of the $# named tests ran and passed; named: $*" >&2
    exit 1
  fi
  echo "engine-tests: ok: ${crate[*]}: $passed tests"
}

run_tests "-p bcachefs-kernel --lib" "${KERNEL_TESTS[@]}"
run_tests "--bin bcachefs" "${CLI_TESTS[@]}"
