#!/bin/bash
# SPDX-License-Identifier: GPL-2.0-only
# Check that the tools/ workspace still builds the engine as bcachefs-tools/ (UPSTREAM + patches/)
# does; tools/ repeats parts of upstream's set-up that a path dependency does not carry over
# (docs/gaps.md G10, docs/pitfalls.md):
# - each [patch.crates-io] entry of tools/Cargo.toml is the same as upstream's, and every upstream
#   entry for a crate in tools/Cargo.lock is in tools/Cargo.toml; one only tools/ has is for a
#   crate that the engine's tree does not have (docs/licences.md, unicode-general-category);
# - ENGINE_RUSTC_BOOTSTRAP (scripts/lib.sh) is upstream's RUSTC_BOOTSTRAP (.cargo/config.toml);
# - every package of the engine's dependency tree (bcachefs-kernel, all targets) that both
#   lockfiles resolve has the same versions and sources in both. A package only one tree has is
#   allowed: features unify per workspace, so tools/ can pull in an optional dependency.
# Offline; needs bcachefs-tools/ applied (scripts/apply-patches.sh). Exits 1 on a difference.
# usage: scripts/tools-sync.sh
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
# shellcheck source=scripts/lib.sh
. "$ROOT/scripts/lib.sh"

[[ $# -eq 0 ]] || { echo "usage: scripts/tools-sync.sh" >&2; exit 2; }
UP=$ROOT/bcachefs-tools
[[ -f "$UP/Cargo.toml" ]] || { echo "tools-sync: no $UP; run scripts/apply-patches.sh" >&2; exit 1; }

# engine_tree DIR: "name version source" of each package of the engine's tree in DIR's workspace.
engine_tree() {
  (cd "$1" && cargo tree --locked --offline -p bcachefs-kernel --target all -e normal,build \
    --prefix none --format '{p}') | sed 's/ (\*)$//; s/ (proc-macro)//' | sort -u
}
up_tree=$(engine_tree "$UP")
our_tree=$(engine_tree "$ROOT/tools")

python3 -I - "$UP" "$ROOT/tools" "$ENGINE_RUSTC_BOOTSTRAP" "$up_tree" "$our_tree" <<'EOF'
import sys, tomllib
from collections import defaultdict
up, ours, bootstrap, up_tree, our_tree = sys.argv[1:]
problems = []

def load(path):
    with open(path, "rb") as f:
        return tomllib.load(f)

up_patch = load(f"{up}/Cargo.toml").get("patch", {}).get("crates-io", {})
our_patch = load(f"{ours}/Cargo.toml").get("patch", {}).get("crates-io", {})
locked = {p["name"] for p in load(f"{ours}/Cargo.lock")["package"]}
up_locked = {p["name"] for p in load(f"{up}/Cargo.lock")["package"]}
in_engine = {line.split(" ", 1)[0] for line in our_tree.splitlines()} | up_locked | up_patch.keys()
for name, spec in our_patch.items():
    if name in in_engine and up_patch.get(name) != spec:
        problems.append(f"[patch.crates-io] {name}: tools/ has {spec}, upstream {up_patch.get(name)}")
for name, spec in up_patch.items():
    if name in locked and name not in our_patch:
        problems.append(f"[patch.crates-io] {name}: upstream patches it ({spec}), tools/ does not")

up_bootstrap = load(f"{up}/.cargo/config.toml").get("env", {}).get("RUSTC_BOOTSTRAP")
if up_bootstrap != bootstrap:
    problems.append(f"RUSTC_BOOTSTRAP: scripts/lib.sh has {bootstrap}, upstream {up_bootstrap}")

def by_name(tree):
    out = defaultdict(set)
    for line in tree.splitlines():
        name, rest = line.split(" ", 1)
        out[name].add(rest)
    return out

up_pkgs, our_pkgs = by_name(up_tree), by_name(our_tree)
common = sorted(up_pkgs.keys() & our_pkgs.keys())
for name in common:
    if up_pkgs[name] != our_pkgs[name]:
        problems.append(f"lockfile: {name}: tools/ has {sorted(our_pkgs[name])}, upstream {sorted(up_pkgs[name])}")

for p in problems:
    print(f"tools-sync: FAIL: {p}")
if problems:
    sys.exit(1)
print(f"tools-sync: ok: {len(our_patch)} [patch.crates-io] entries, RUSTC_BOOTSTRAP, "
      f"{len(common)} engine packages with the same versions as upstream's lockfile")
EOF
