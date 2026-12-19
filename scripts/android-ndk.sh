#!/bin/bash
# SPDX-License-Identifier: GPL-2.0-only
# The Android NDK at a pinned sha256 into $ABFS/toolchain, and $ABFS/env.sh, the environment every
# Android build sources (scripts/android-env.sh): the NDK, its host tools and sysroot (NDK_BIN,
# NDK_SYSROOT), the apps' minSdk (ANDROID_MIN_SDK), the compiler for that API level and the
# archiver for aarch64-linux-android, and CARGO_TARGET_DIR.
# Writes env.sh on every run. Linux x86_64 only: the NDK's host tools are linux-x86_64
# (docs/android-build.md).
# usage: scripts/android-ndk.sh
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
# shellcheck source=scripts/lib.sh
. "$ROOT/scripts/lib.sh"

[ $# -eq 0 ] || { echo "usage: scripts/android-ndk.sh" >&2; exit 2; }
need_linux_x86_64

NDK_RELEASE=r27c
# The apps' minSdk (android-build.sh passes it to Gradle, seccomp-probe-app.sh to aapt2) and the
# API level of the compiler: the one place it is set.
ANDROID_MIN_SDK=29
NDK_DIR=$ABFS/toolchain/ndk-$NDK_RELEASE
# sha256 of Google's zip, whose size and sha1 are the ones in Google's SDK repository manifest
# (repository2-3.xml, package ndk;27.2.12479018).
fetch "https://dl.google.com/android/repository/android-ndk-$NDK_RELEASE-linux.zip" \
  59c2f6dc96743b5daf5d1626684640b20a6bd2b1d85b13156b90333741bad5cc "$NDK_DIR"

NDK_HOME=$NDK_DIR/android-ndk-$NDK_RELEASE
PREBUILT=$NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64
BIN=$PREBUILT/bin
[ -x "$BIN/aarch64-linux-android$ANDROID_MIN_SDK-clang" ] ||
  { echo "android-ndk: no aarch64-linux-android$ANDROID_MIN_SDK-clang in $BIN" >&2; exit 1; }

cat > "$ABFS/env.sh.tmp" <<EOF
# Written by scripts/android-ndk.sh; sourced by scripts/android-env.sh. Do not edit: rerun it.
export ANDROID_NDK_HOME=$NDK_HOME
export NDK_BIN=$BIN
export NDK_SYSROOT=$PREBUILT/sysroot
export ANDROID_MIN_SDK=$ANDROID_MIN_SDK
export PATH=\$HOME/.cargo/bin:$BIN:\$PATH
export CC_aarch64_linux_android=$BIN/aarch64-linux-android$ANDROID_MIN_SDK-clang
export AR_aarch64_linux_android=$BIN/llvm-ar
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER=$BIN/aarch64-linux-android$ANDROID_MIN_SDK-clang
export CARGO_TARGET_DIR=$ABFS/target
EOF
mv "$ABFS/env.sh.tmp" "$ABFS/env.sh"
echo "android-ndk: NDK $NDK_RELEASE in $NDK_HOME; wrote $ABFS/env.sh"
