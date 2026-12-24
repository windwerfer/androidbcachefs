# shellcheck shell=bash
# shellcheck disable=SC2034 # the variables set here are for the scripts that source this file
# SPDX-License-Identifier: GPL-2.0-only
# Helpers the scripts share; sourced after ROOT is set. Sets ABFS, the one root of everything the
# scripts write outside the repository (AGENTS.md section 1.5), ENGINE_RUSTC_BOOTSTRAP,
# ANDROID_SMOKE_OUT and ANDROID_SMOKE_APK, APP_OUT, APP_APK_DEBUG and APP_APK_RELEASE, and defines
# the functions below.

ABFS=${ABFS:-/var/tmp/abfs}

# upstream_field sha|url: that field of the pin in UPSTREAM; fails when it is missing.
upstream_field() {
  local value
  value=$(sed -n "s/^$1=//p" "$ROOT/UPSTREAM")
  [[ -n "$value" ]] || { echo "$(basename "$0"): UPSTREAM needs $1=" >&2; return 1; }
  printf '%s\n' "$value"
}

# scratch_dir NAME PATH: PATH resolved (realpath -m: no `..`, no trailing slash, links followed),
# printed; fails, naming NAME, unless it is at least one component below $ABFS or /tmp, the only
# trees a script may remove (AGENTS.md section 1.5).
scratch_dir() {
  local path top
  path=$(realpath -m -- "$2")
  top=$(realpath -m -- "$ABFS")
  case "$path" in
    "$top"/?*|/tmp/?*) printf '%s\n' "$path" ;;
    *) echo "$(basename "$0"): $1 must be below $ABFS or /tmp, not $2" >&2; return 1 ;;
  esac
}

# build_commit: the commit of this checkout, `-dirty` after it if a tracked file differs from it. Nothing
# where git does not say: a build goes on without.
build_commit() {
  local commit changes
  commit=$(git -C "$ROOT" rev-parse --short=12 HEAD 2>/dev/null) || return 0
  changes=$(git -C "$ROOT" status --porcelain --untracked-files=no 2>/dev/null) || return 0
  printf '%s\n' "$commit${changes:+-dirty}"
}

# The clone's commits carry the identity of this repository.
export_identity() {
  local name email
  name=$(git -C "$ROOT" config user.name)
  email=$(git -C "$ROOT" config user.email)
  export GIT_COMMITTER_NAME=${GIT_COMMITTER_NAME:-$name} GIT_COMMITTER_EMAIL=${GIT_COMMITTER_EMAIL:-$email}
  export GIT_AUTHOR_NAME=${GIT_AUTHOR_NAME:-$name} GIT_AUTHOR_EMAIL=${GIT_AUTHOR_EMAIL:-$email}
}

# format_series SHA DIR: the clone's commits above SHA as patches in DIR. The output
# depends on their content only, so it can be compared with patches/.
format_series() {
  git -C "$ROOT/bcachefs-tools" format-patch -q --no-signature --zero-commit --full-index -N -o "$2" "$1..HEAD"
}

# As bcachefs-tools/.cargo/config.toml, which a build in tools/ does not read: the engine's crates
# use unstable features, allowed for those crates alone, by name.
ENGINE_RUSTC_BOOTSTRAP=bcachefs_kernel,bcachefs_errno,bcachefs_vstructs

# compare_manifest NAME EXPECT ACTUAL: the manifest of what the engine read (ACTUAL) against
# EXPECT; the diff goes to ACTUAL.diff and, when they differ, to the log. Fails when they differ.
compare_manifest() {
  if diff -u "$2" "$3" > "$3.diff"; then
    echo "$1: ok: $(wc -l < "$2") entries read through the engine match $2"
  else
    sed 's/^/  diff: /' "$3.diff"
    return 1
  fi
}

# fetch URL SHA256 DIR [STRIP]: download URL into $ABFS/dl, check it against SHA256 and unpack it
# into DIR (a zip or a tarball; a tarball without its first STRIP path components). Does nothing
# when DIR exists. The one way the scripts download a file they keep.
fetch() {
  local dl=$ABFS/dl
  local file=$dl/${1##*/} tmp=$3.tmp strip=${4:-0}
  [[ -d "$3" ]] && return
  mkdir -p "$dl" "$(dirname "$3")"
  if ! echo "$2  $file" | sha256sum -c --status 2>/dev/null; then
    curl --proto '=https' -sSfL -o "$file" "$1"
    echo "$2  $file" | sha256sum -c --quiet
  fi
  rm -rf "$tmp"
  mkdir "$tmp"
  case $file in
    *.zip)
      [[ "$strip" -eq 0 ]] || { echo "fetch: cannot strip components of a zip: $file" >&2; return 1; }
      unzip -q "$file" -d "$tmp" ;;
    *) tar xf "$file" -C "$tmp" --strip-components="$strip" ;;
  esac
  mv "$tmp" "$3"
}

# print_toolchain NAME DIR: the Rust toolchain that builds in DIR (rust-toolchain.toml is looked
# up from there, so a file upstream adds would show; docs/gaps.md G4) and the NDK, for the log.
print_toolchain() {
  local ndk=none
  local props=${ANDROID_NDK_HOME-}/source.properties
  if [[ -n "${ANDROID_NDK_HOME-}" ]] && [[ -f "$props" ]]; then
    ndk="$(sed -n 's/^Pkg.ReleaseName = //p' "$props") ($(sed -n 's/^Pkg.Revision = //p' "$props"))"
  elif [[ -n "${ANDROID_NDK_HOME-}" ]]; then
    ndk="unknown (no $props)"
  fi
  echo "$1: $(cd "$2" && rustc -V), $(cd "$2" && cargo -V), NDK $ndk"
}

# need_adb: ADB is $ADB, or the adb on PATH; fails when there is none. The adb server is the one
# adb itself finds (ADB_SERVER_SOCKET if the caller set it; docs/android-build.md).
need_adb() {
  ADB=${ADB:-$(command -v adb || true)}
  [[ -n "$ADB" ]] || { echo "$(basename "$0"): no adb: set ADB or put adb on PATH (docs/android-build.md)" >&2; exit 1; }
}

# need_linux_x86_64: fails unless this is a Linux x86_64 host, the one host the pinned downloads
# (NDK, JDK, shellcheck) are built for (docs/android-build.md).
need_linux_x86_64() {
  local host
  host="$(uname -s) $(uname -m)"
  [[ "$host" = "Linux x86_64" ]] ||
    { echo "$(basename "$0"): the pinned tools are for Linux x86_64, this is $host" >&2; exit 1; }
}

# The Android smoke test's build output (scripts/android-build.sh) and its APK.
ANDROID_SMOKE_OUT=$ABFS/build/android-smoke
ANDROID_SMOKE_APK=$ANDROID_SMOKE_OUT/gradle/app/outputs/apk/debug/app-debug.apk
# The app's build output (tools/app, scripts/android-build.sh) and its two APKs: the debug one
# (with the image root, decision E11) and the release one (unsigned).
APP_OUT=$ABFS/build/app
APP_APK_DEBUG=$APP_OUT/gradle/outputs/apk/debug/abfs-app-debug.apk
APP_APK_RELEASE=$APP_OUT/gradle/outputs/apk/release/abfs-app-release-unsigned.apk
