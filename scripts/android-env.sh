# shellcheck shell=bash
# SPDX-License-Identifier: GPL-2.0-only
# Environment to build for aarch64-linux-android; source it. The variables are
# per target, so host builds in the same shell are unaffected.

# shellcheck source=scripts/lib.sh
. "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
[ -f "$ABFS/env.sh" ] ||
  { echo "$(basename "$0"): no $ABFS/env.sh: run scripts/android-ndk.sh (docs/android-build.md)" >&2; exit 1; }
# shellcheck source=/dev/null
. "$ABFS/env.sh"
# The compiler and archiver for the C code, from env.sh; named here so a missing one fails clearly.
CC_aarch64_linux_android=${CC_aarch64_linux_android:?"not set by $ABFS/env.sh"}
AR_aarch64_linux_android=${AR_aarch64_linux_android:?"not set by $ABFS/env.sh"}

SYSROOT=$ABFS/sysroot
export PKG_CONFIG_ALLOW_CROSS_aarch64_linux_android=1
export PKG_CONFIG_LIBDIR_aarch64_linux_android=$SYSROOT/lib/pkgconfig
export BINDGEN_EXTRA_CLANG_ARGS_aarch64_linux_android="--sysroot=$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/sysroot"
