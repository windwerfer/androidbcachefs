#!/bin/bash
# SPDX-License-Identifier: GPL-2.0-only
# What goes into the Android smoke test's native library and APK, with licences, for
# docs/licences.md: the Rust crates linked into libabfs_android_smoke.so (cargo metadata for
# aarch64-linux-android, normal dependencies; proc-macro crates and what only they use run at
# build time and are listed apart), the Java libraries in the APK (the Gradle lockfile's
# debugRuntimeClasspath) and the size of the Kotlin layer. Reads only; no network if the crates
# are fetched (cargo metadata --locked).
# usage: scripts/licences.sh
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
# shellcheck source=scripts/lib.sh
. "$ROOT/scripts/lib.sh"

[ $# -eq 0 ] || { echo "usage: scripts/licences.sh" >&2; exit 2; }

ROOT_CRATE=abfs-android-smoke
ANDROID_TARGET=aarch64-linux-android
LOCKFILE=$ROOT/tools/android-smoke/app/gradle.lockfile
KOTLIN_SRC=$ROOT/tools/android-smoke/app/src

echo "## Rust crates in the .so ($ROOT_CRATE, $ANDROID_TARGET)"
(cd "$ROOT/tools" && cargo metadata --locked --format-version 1 --filter-platform "$ANDROID_TARGET") |
  python3 -I -c '
import collections, json, sys
root_name = sys.argv[1]
meta = json.load(sys.stdin)
packages = {p["id"]: p for p in meta["packages"]}
deps = {n["id"]: n["deps"] for n in meta["resolve"]["nodes"]}
def is_macro(i):
    return any("proc-macro" in t["kind"] for t in packages[i]["targets"])
def walk(start, into_macros):
    seen, todo = set(), [start]
    while todo:
        i = todo.pop()
        if i in seen:
            continue
        seen.add(i)
        for d in deps[i]:
            if any(k["kind"] is None for k in d["dep_kinds"]) and (into_macros or not is_macro(d["pkg"])):
                todo.append(d["pkg"])
    return seen
root = next(i for i, p in packages.items() if p["name"] == root_name)
linked = walk(root, False)
build_time = walk(root, True) - linked
def table(ids):
    by = collections.defaultdict(list)
    for i in ids:
        p = packages[i]
        by[p["license"] or "(none in Cargo.toml)"].append(p["name"] + " " + p["version"])
    for lic, names in sorted(by.items(), key=lambda kv: (-len(kv[1]), kv[0])):
        print("- %s (%d): %s" % (lic, len(names), ", ".join(sorted(names))))
print(f"{len(linked)} crates linked:")
table(linked)
print(f"{len(build_time)} crates at build time only (proc macros and their dependencies):")
table(build_time)
' "$ROOT_CRATE"

echo
echo "## Java libraries in the APK (debugRuntimeClasspath, ${LOCKFILE#"$ROOT"/})"
grep -E '(^|[=,])debugRuntimeClasspath(,|$)' "$LOCKFILE" | cut -d= -f1 | sed 's/^/- /'

echo
echo "## The Kotlin layer"
mapfile -t kotlin < <(find "$KOTLIN_SRC" -name '*.kt' | sort)
echo "${#kotlin[@]} Kotlin files, $(cat "${kotlin[@]}" | wc -l) lines: ${kotlin[*]#"$ROOT"/}"
