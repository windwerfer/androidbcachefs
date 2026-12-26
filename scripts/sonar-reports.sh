#!/bin/bash
# SPDX-License-Identifier: GPL-2.0-only
# The two reports SonarCloud imports (.github/workflows/sonarcloud.yml, sonar-project.properties),
# for the tools/ workspace, written to OUTDIR: clippy-report.json (`cargo clippy
# --message-format=json`, every target; its paths of tools/ members made relative to the
# repository, as SonarCloud resolves them from there) and lcov.info (`cargo llvm-cov`; needs
# cargo-llvm-cov and the llvm-tools-preview component): the workspace's tests, and those that need
# the images of scripts/make-test-image.sh, made here below $ABFS/images/sonar, as host-smoke.sh
# runs them. A failing test fails the script; clippy gates on nothing here, lint.sh does.
# A child process that is killed or aborts writes no profile: what only the cases of
# tools/app/rust/tests/damage.rs run is not counted, the checks in the processes of its parts are.
# The coverage of each file is printed. Log of the tests on images: $ABFS/logs/sonar-images.log.
# OUTDIR is in the repository (the workflow uses its root; .gitignore lists the two files), or
# below $ABFS or /tmp.
# usage: scripts/sonar-reports.sh OUTDIR
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
# shellcheck source=scripts/lib.sh
. "$ROOT/scripts/lib.sh"

[[ $# -eq 1 ]] || { echo "usage: scripts/sonar-reports.sh OUTDIR" >&2; exit 2; }
OUT=$(realpath -m -- "$1")
case "$OUT" in
  "$ROOT"|"$ROOT"/*) ;;
  *) OUT=$(scratch_dir OUTDIR "$OUT") ;;
esac
IMAGES=$ABFS/images/sonar
LOG=$ABFS/logs/sonar-images.log
mkdir -p "$OUT" "$(dirname "$LOG")"
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-$ABFS/target}

# Before RUSTC_BOOTSTRAP is set, as in host-smoke.sh: the CLI is built with upstream's own settings.
rm -rf "$IMAGES"
for kind in smoke compressed nochecksum encrypted many links unclean; do
  "$ROOT/scripts/make-test-image.sh" --kind "$kind" "$IMAGES/$kind" | tail -n 1
done
# The three images of tools/app/rust/tests/state.rs, as host-smoke.sh makes them.
BCACHEFS=$CARGO_TARGET_DIR/release/bcachefs
mkdir "$IMAGES/state"
cp --sparse=always "$IMAGES/smoke/smoke.img" "$IMAGES/state/check-due.img"
cp --sparse=always "$IMAGES/smoke/smoke.img" "$IMAGES/state/errors-panic.img"
truncate -s 64M "$IMAGES/state/only-formatted.img"
"$BCACHEFS" recovery-pass --set check_extents "$IMAGES/state/check-due.img"
"$BCACHEFS" set-fs-option --errors=panic "$IMAGES/state/errors-panic.img"
"$BCACHEFS" format --quiet "$IMAGES/state/only-formatted.img"

export RUSTC_BOOTSTRAP=$ENGINE_RUSTC_BOOTSTRAP
cd "$ROOT/tools"

cargo clippy --locked --workspace --all-targets --message-format=json > "$OUT/clippy-raw.json"
python3 -I - "$OUT/clippy-raw.json" "$OUT/clippy-report.json" <<'EOF'
import json, sys

def rebase(node):
    if isinstance(node, dict):
        name = node.get("file_name")
        if isinstance(name, str) and not name.startswith("/") and not name.startswith("<"):
            node["file_name"] = "tools/" + name
        for value in node.values():
            rebase(value)
    elif isinstance(node, list):
        for value in node:
            rebase(value)

with open(sys.argv[1]) as src, open(sys.argv[2], "w") as dst:
    for line in src:
        message = json.loads(line)
        rebase(message)
        dst.write(json.dumps(message) + "\n")
EOF
rm "$OUT/clippy-raw.json"
echo "sonar-reports: $OUT/clippy-report.json: $(grep -c '"reason": "compiler-message"' "$OUT/clippy-report.json" || true) messages"

# One profile for all runs, as one report reads one: release, which the tests on images need for
# their time limits. Every run is of the whole workspace, so that the engine is built once.
COV=(--no-report --locked --release --workspace)
cargo llvm-cov clean --workspace
cargo llvm-cov "${COV[@]}"

export ABFS_APP_IMAGES=$IMAGES ABFS_FS_READ_IMAGES=$IMAGES/smoke
# image_tests PASSED COUNT ARGUMENT...: `cargo llvm-cov ARGUMENT...`, its output added to $LOG;
# fails if it does, or unless COUNT lines match PASSED: a test that did not run is no pass.
image_tests() {
  local passed=$1 count=$2 out=$LOG.part status=0 found
  shift 2
  cargo llvm-cov "${COV[@]}" --quiet "$@" < /dev/null > "$out" 2>&1 || status=$?
  cat "$out" >> "$LOG"
  found=$(grep -acE -- "$passed" "$out" || true)
  if [[ "$status" -ne 0 ]] || [[ "$found" -ne "$count" ]]; then
    tail -n 40 "$out" | sed 's/^/  /' >&2
    echo "sonar-reports: tests on images failed: exit $status, $found of $count passed (log $LOG)" >&2
    return 1
  fi
  rm "$out"
  echo "sonar-reports: ok: $count tests on images: $*"
}
: > "$LOG"
image_tests '^test result: ok\. 1 passed' 1 --lib -- --ignored --exact \
  tests::damage_nobody_saw_before_the_close_is_told_by_it
# Two of them are called image: tools/fs-read's and the app's.
image_tests '^(image|errors|state|report|damage): passed$' 6 \
  --test image --test errors --test state --test report --test damage -- --ignored --nocapture
image_tests '^test result: ok\. 1 passed' 1 --test foreign -- --ignored
image_tests '^rescue: passed$' 1 --test rescue -- --ignored

cargo llvm-cov report --locked --release --lcov --output-path "$OUT/lcov.info"
awk -F: -v root="$ROOT/" '
  function line(hit, all, name) {
    printf "sonar-reports: %5.1f%% %5d of %5d lines: %s\n", all ? 100 * hit / all : 100, hit, all, name
  }
  /^SF:/ { name = substr($0, 4); if (index(name, root) == 1) name = substr(name, length(root) + 1) }
  /^LH:/ { hit = $2 }
  /^LF:/ { all = $2 }
  /^end_of_record/ { line(hit, all, name); hits += hit; alls += all }
  END { line(hits, alls, "all of them") }
' "$OUT/lcov.info"
echo "sonar-reports: $OUT/lcov.info: $(grep -c '^SF:' "$OUT/lcov.info") source files"
