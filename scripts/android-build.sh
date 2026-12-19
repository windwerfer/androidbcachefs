#!/bin/bash
# SPDX-License-Identifier: GPL-2.0-only
# Build the Android smoke test without a device: the native library (tools/android-smoke/rust)
# for aarch64-linux-android and the debug APK with it (tools/android-smoke), from the pinned
# toolchain (docs/android-build.md). Checks that the library exports the JNI functions the app
# calls and needs no shared library outside NEEDED_OK, and checks the usbfs transport's ABI
# against the NDK's header (a host test of tools/block-source). Output below $ABFS/build/android-smoke;
# scripts/android-smoke.sh runs this first. Gradle resolves only the locked versions and checks
# every file it downloads against tools/android-smoke/gradle/verification-metadata.xml;
# --write-locks rewrites the lockfiles and that file instead (after a pin change; review the diff).
# usage: scripts/android-build.sh [--write-locks]
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
# shellcheck source=scripts/android-env.sh
. "$ROOT/scripts/android-env.sh"

GRADLE_LOCKS=()
case "${1-}" in
  --write-locks) GRADLE_LOCKS=(--rerun-tasks --write-locks --write-verification-metadata sha256) ;;
  "") ;;
  *) echo "usage: scripts/android-build.sh [--write-locks]" >&2; exit 2 ;;
esac

# The native methods of SmokeActivity.java.
JNI_EXPORTS=(Java_org_androidbcachefs_smoke_SmokeActivity_runSmoke
  Java_org_androidbcachefs_smoke_SmokeActivity_runUsbSmoke
  Java_org_androidbcachefs_smoke_SmokeActivity_usbNotOpened)
# What the library may link against: the system libraries every app has.
NEEDED_OK=(libc.so libdl.so libm.so libz.so liblog.so)
USBFS_ABI_TEST=usb::usbfs::tests::usb_usbfs_abi_ndk_header

"$ROOT/scripts/android-deps.sh"
"$ROOT/scripts/apply-patches.sh"
print_toolchain android-build "$ROOT/tools"
(cd "$ROOT/tools" && RUSTC_BOOTSTRAP=$ENGINE_RUSTC_BOOTSTRAP \
  cargo build --locked --release --quiet --target aarch64-linux-android -p abfs-android-smoke)
SO=$CARGO_TARGET_DIR/aarch64-linux-android/release/libabfs_android_smoke.so

exports=$("$NDK_BIN/llvm-nm" -D --defined-only "$SO")
for export in "${JNI_EXPORTS[@]}"; do
  grep -qw "T $export" <<< "$exports" ||
    { echo "android-build: FAIL: $SO does not export $export" >&2; exit 1; }
done
mapfile -t needed < <("$NDK_BIN/llvm-readelf" -d "$SO" | sed -n 's/.*(NEEDED).*\[\(.*\)\]$/\1/p')
for lib in "${needed[@]}"; do
  [[ " ${NEEDED_OK[*]} " == *" $lib "* ]] ||
    { echo "android-build: FAIL: $SO needs $lib, not in: ${NEEDED_OK[*]}" >&2; exit 1; }
done
echo "android-build: $SO exports ${JNI_EXPORTS[*]}, needs ${needed[*]}"

# The usbfs transport's ioctl numbers and structures against the NDK's linux/usbdevice_fs.h: a
# host test that compiles its checks with the NDK's compiler.
abi=$(cd "$ROOT/tools" && RUSTC_BOOTSTRAP=$ENGINE_RUSTC_BOOTSTRAP cargo test --locked --release \
  --quiet -p abfs-block-source --lib -- --ignored --exact "$USBFS_ABI_TEST" 2>&1) ||
  { printf '%s\n' "$abi" >&2; echo "android-build: FAIL: $USBFS_ABI_TEST" >&2; exit 1; }
grep -q "test result: ok. 1 passed" <<< "$abi" ||
  { printf '%s\n' "$abi" >&2; echo "android-build: FAIL: $USBFS_ABI_TEST did not run" >&2; exit 1; }
echo "android-build: usbfs ioctls and structures match the NDK's linux/usbdevice_fs.h"

mkdir -p "$ANDROID_SMOKE_OUT/jniLibs/arm64-v8a"
cp "$SO" "$ANDROID_SMOKE_OUT/jniLibs/arm64-v8a/"
# shellcheck source=scripts/android-toolchain.sh
. "$ROOT/scripts/android-toolchain.sh"
"$GRADLE" -q -p "$ROOT/tools/android-smoke" --no-daemon --console=plain \
  --project-cache-dir "$ANDROID_SMOKE_OUT/project-cache" -PabfsOut="$ANDROID_SMOKE_OUT" \
  -PabfsMinSdk="$ANDROID_MIN_SDK" -PabfsCompileSdk="$ANDROID_COMPILE_SDK" \
  -PabfsBuildTools="$ANDROID_BUILD_TOOLS" \
  "${GRADLE_LOCKS[@]}" assembleDebug
[ -f "$ANDROID_SMOKE_APK" ] || { echo "android-build: FAIL: no APK at $ANDROID_SMOKE_APK" >&2; exit 1; }
echo "android-build: $ANDROID_SMOKE_APK ($(stat -c %s "$ANDROID_SMOKE_APK") bytes)"
