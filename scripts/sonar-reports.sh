#!/bin/bash
# SPDX-License-Identifier: GPL-2.0-only
# The two reports SonarCloud imports (.github/workflows/sonarcloud.yml, sonar-project.properties),
# for the tools/ workspace, written to OUTDIR: clippy-report.json (`cargo clippy
# --message-format=json`, every target; its paths of tools/ members made relative to the
# repository, as SonarCloud resolves them from there) and lcov.info (`cargo llvm-cov`, the
# workspace's tests; needs cargo-llvm-cov and the llvm-tools-preview component). Needs
# bcachefs-tools/ applied (scripts/apply-patches.sh). Gates on nothing: lint.sh is the clippy gate.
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
mkdir -p "$OUT"
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-$ABFS/target}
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

cargo llvm-cov --locked --workspace --lcov --output-path "$OUT/lcov.info"
echo "sonar-reports: $OUT/lcov.info: $(grep -c '^SF:' "$OUT/lcov.info") source files"
