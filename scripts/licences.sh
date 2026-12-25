#!/bin/bash
# SPDX-License-Identifier: GPL-2.0-only
# What goes into the Android native libraries and APKs, with licences, for docs/licences.md: the
# Rust crates linked into the app's libabfs_app.so and the smoke test's libabfs_android_smoke.so
# (cargo metadata for aarch64-linux-android, normal dependencies; proc-macro crates and what only
# they use run at build time and are listed apart; the second library's list only as its
# difference from the first), the Java libraries in each APK (the Gradle lockfiles' debug and
# release runtime classpaths) and the size of the Java glue, per project and source set (decision
# E8). Fails if a crate's licence is not one tools/deny.toml allows, so also on one that is
# Apache-2.0 only (cargo deny, hosted, reads the same list), and if a Kotlin file is in the
# repository (decisions.md, 2026-12-17). Reads only; no network if the crates are fetched (cargo
# metadata --locked).
# usage: scripts/licences.sh
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
# shellcheck source=scripts/lib.sh
. "$ROOT/scripts/lib.sh"

[[ $# -eq 0 ]] || { echo "usage: scripts/licences.sh" >&2; exit 2; }

APP_CRATE=abfs-app
SMOKE_CRATE=abfs-android-smoke
ANDROID_TARGET=aarch64-linux-android
# The Gradle lockfile of each APK's project, and the runtime classpaths it builds.
LOCKFILES=("$ROOT/tools/app/gradle.lockfile" "$ROOT/tools/android-smoke/app/gradle.lockfile")
CLASSPATHS=(debugRuntimeClasspath releaseRuntimeClasspath)
# The Java glue, by project and source set.
JAVA_SRCS=("$ROOT/tools/app/src/main" "$ROOT/tools/app/src/debug" "$ROOT/tools/android-smoke/app/src")

echo "## Rust crates in the .so ($APP_CRATE; $SMOKE_CRATE as a difference; $ANDROID_TARGET)"
(cd "$ROOT/tools" && cargo metadata --locked --format-version 1 --filter-platform "$ANDROID_TARGET") |
  python3 -I -c '
import collections, json, re, sys, tomllib
first_name, second_name = sys.argv[1], sys.argv[2]
with open(sys.argv[3], "rb") as f:
    policy = tomllib.load(f)["licenses"]
clarified = {c["crate"]: c["expression"] for c in policy["clarify"]}
def fits(expression):
    # SPDX: WITH binds first, then AND, then OR; the old "MIT/Apache-2.0" means OR.
    tokens = re.findall(r"[()]|[^\s()]+", expression.replace("/", " OR "))
    def one():
        token = tokens.pop(0)
        if token == "(":
            answer = either()
            if tokens.pop(0) != ")":
                raise ValueError(expression)
            return answer
        if tokens[:1] == ["WITH"]:
            token = " ".join([token, tokens.pop(0), tokens.pop(0)])
        return token in policy["allow"]
    def all_of():
        answer = one()
        while tokens[:1] == ["AND"]:
            tokens.pop(0)
            answer = one() and answer
        return answer
    def either():
        answer = all_of()
        while tokens[:1] == ["OR"]:
            tokens.pop(0)
            answer = all_of() or answer
        return answer
    answer = either()
    if tokens:
        raise ValueError(expression)
    return answer
# The check itself, tried at every run: what must pass and what must not.
for expression, expected in {
    "MIT OR Apache-2.0": True, "MIT/Apache-2.0": True, "Apache-2.0 OR GPL-2.0-only": True,
    "Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT": True, "(MIT OR Apache-2.0) AND Unicode-3.0": True,
    "Apache-2.0": False, "Apache-2.0 AND MIT": False, "MIT AND (Apache-2.0 OR MPL-2.0)": False, "GPL-3.0-only": False,
}.items():
    if fits(expression) != expected:
        sys.exit(f"licences: FAIL: the check takes {expression!r} for {not expected}")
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
def root(name):
    return next(i for i, p in packages.items() if p["name"] == name)
def names(ids):
    return ", ".join(sorted(packages[i]["name"] + " " + packages[i]["version"] for i in ids)) or "none"
def table(ids):
    by = collections.defaultdict(list)
    for i in ids:
        by[packages[i]["license"] or "(none in Cargo.toml)"].append(i)
    for lic, group in sorted(by.items(), key=lambda kv: (-len(kv[1]), kv[0])):
        print("- %s (%d): %s" % (lic, len(group), names(group)))
first, second = root(first_name), root(second_name)
linked = walk(first, False)
build_time = walk(first, True) - linked
print(f"{len(linked)} crates linked:")
table(linked)
print(f"{len(build_time)} crates at build time only (proc macros and their dependencies):")
table(build_time)
other = walk(second, False)
print(f"{second_name}: {len(other)} crates linked; not in {first_name}: {names(other - linked - {second})}; "
      f"in {first_name} only: {names(linked - other - {first})}")
def licence(i):
    return packages[i]["license"] or clarified.get(packages[i]["name"]) or "none"
refused = [i for i in linked | build_time | other if not fits(licence(i))]
if refused:
    sys.exit("licences: FAIL: not allowed by tools/deny.toml: " +
             "; ".join(sorted(f"{names([i])} ({licence(i)})" for i in refused)))
' "$APP_CRATE" "$SMOKE_CRATE" "$ROOT/tools/deny.toml"

for lockfile in "${LOCKFILES[@]}"; do
  for classpath in "${CLASSPATHS[@]}"; do
    echo
    echo "## Java libraries in the APK ($classpath, ${lockfile#"$ROOT"/})"
    mapfile -t libs < <(grep -E "(^|[=,])$classpath(,|\$)" "$lockfile" | cut -d= -f1 | grep -vx empty || true)
    if [[ "${#libs[@]}" -eq 0 ]]; then echo "- none"; else printf -- '- %s\n' "${libs[@]}"; fi
  done
done

echo
echo "## The Java glue"
total=0
for src in "${JAVA_SRCS[@]}"; do
  mapfile -t java < <(find "$src" -name '*.java' | sort)
  lines=0
  [[ "${#java[@]}" -eq 0 ]] || lines=$(cat "${java[@]}" | wc -l)
  total=$((total + lines))
  echo "${src#"$ROOT"/}: ${#java[@]} Java files, $lines lines: ${java[*]##*/}"
done
echo "$total lines of Java in all"
mapfile -t kotlin < <(git -C "$ROOT" ls-files -co --exclude-standard -- '*.kt')
echo "${#kotlin[@]} Kotlin files"
[[ "${#kotlin[@]}" -eq 0 ]] || { echo "licences: FAIL: Kotlin in the repository: ${kotlin[*]}" >&2; exit 1; }
