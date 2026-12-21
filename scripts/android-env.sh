# shellcheck shell=bash
# SPDX-License-Identifier: GPL-2.0-only
# Environment to build for aarch64-linux-android; source it. The variables are
# per target, so host builds in the same shell are unaffected. Sets what lib.sh and
# $ABFS/env.sh set, SYSROOT, and exports the target's pkg-config and bindgen variables.

# shellcheck source=scripts/lib.sh
. "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
[[ -f "$ABFS/env.sh" ]] ||
  { echo "$(basename "$0"): no $ABFS/env.sh: run scripts/android-ndk.sh (docs/android-build.md)" >&2; exit 1; }
# shellcheck source=/dev/null
. "$ABFS/env.sh"
# What env.sh sets (android-ndk.sh); named here so a missing one fails clearly: the compiler and
# archiver for the C code, the NDK's host tools and sysroot (the one place their path is spelled),
# and the apps' minSdk.
CC_aarch64_linux_android=${CC_aarch64_linux_android:?"not set by $ABFS/env.sh"}
AR_aarch64_linux_android=${AR_aarch64_linux_android:?"not set by $ABFS/env.sh"}
NDK_BIN=${NDK_BIN:?"not set by $ABFS/env.sh: rerun scripts/android-ndk.sh"}
NDK_SYSROOT=${NDK_SYSROOT:?"not set by $ABFS/env.sh: rerun scripts/android-ndk.sh"}
ANDROID_MIN_SDK=${ANDROID_MIN_SDK:?"not set by $ABFS/env.sh: rerun scripts/android-ndk.sh"}

SYSROOT=$ABFS/sysroot
export PKG_CONFIG_ALLOW_CROSS_aarch64_linux_android=1
export PKG_CONFIG_LIBDIR_aarch64_linux_android=$SYSROOT/lib/pkgconfig
export BINDGEN_EXTRA_CLANG_ARGS_aarch64_linux_android="--sysroot=$NDK_SYSROOT"
