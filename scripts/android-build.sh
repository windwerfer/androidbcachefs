#!/bin/bash
# SPDX-License-Identifier: GPL-2.0-only
# Build the Android layer without a device, from the pinned toolchain (docs/android-build.md): the
# smoke test's native library (tools/android-smoke/rust) for aarch64-linux-android and its debug
# APK (tools/android-smoke); the app's native library (tools/app/rust) twice, with the feature
# debug-image for the debug APK (the image root, decision E11) and without it for the release one,
# and the app's two APKs (tools/app; the release one unsigned); then Android lint on the app, with
# Gradle offline (gaps.md G16). Checks that each library exports the JNI functions its Java calls
# and needs no shared library outside NEEDED_OK (the app's one more, libEGL.so), that the release
# library and APK have no trace of the debug-only call and the library none of the debug build's lines
# about the screens, that each APK carries its library, and the
# manifests' protection (plan-goal5 4.1); and checks the usbfs transport's ABI against the NDK's header (a host test of
# tools/block-source). Output below $ABFS/build/android-smoke and $ABFS/build/app;
# scripts/android-smoke.sh runs this first. Gradle resolves only the locked versions and checks
# every file it downloads against each project's gradle/verification-metadata.xml; --write-locks
# rewrites the lockfiles and those files instead (after a pin change; review the diff).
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
# The native methods the app's Java declares (tools/app/rust/src/jni.rs).
APP_EXPORTS=(Java_org_androidbcachefs_UsbVolumes_open Java_org_androidbcachefs_UsbVolumes_close
  Java_org_androidbcachefs_UsbVolumes_filesDir Java_org_androidbcachefs_UsbVolumes_worse
  Java_org_androidbcachefs_UsbVolumes_notOpened Java_org_androidbcachefs_DiskService_notice
  Java_org_androidbcachefs_DiskService_front Java_org_androidbcachefs_DiskService_answered
  Java_org_androidbcachefs_UiView_created Java_org_androidbcachefs_UiView_resumed
  Java_org_androidbcachefs_UiView_window Java_org_androidbcachefs_UiView_touch
  Java_org_androidbcachefs_UiView_goBack Java_org_androidbcachefs_UiView_draw
  Java_org_androidbcachefs_UiView_due Java_org_androidbcachefs_UiView_action
  Java_org_androidbcachefs_MainActivity_status Java_org_androidbcachefs_Provider_roots
  Java_org_androidbcachefs_Provider_document Java_org_androidbcachefs_Provider_children
  Java_org_androidbcachefs_Provider_open Java_org_androidbcachefs_Provider_read
  Java_org_androidbcachefs_Provider_isChild Java_org_androidbcachefs_Provider_release)
# The debug APK's one more (jni-boundary.md, *Debug-only*): never in the release library.
DEBUG_EXPORT=Java_org_androidbcachefs_DebugImageActivity_openImage
DEBUG_CLASS=org.androidbcachefs.DebugImageActivity
# The debug APK's provider self-check (owner decision 2026-12-20, option A): never in the release.
CHECK_CLASS=org.androidbcachefs.ProviderCheck
# What the debug library logs of its screens for scripts/ui-smoke.sh (tools/app/rust/src/view/watch.rs):
# never in the release library.
SCREEN_LINE="ui-smoke: screen size="
# What a library may link against: the system libraries every app has.
NEEDED_OK=(libc.so libdl.so libm.so libz.so liblog.so)
USBFS_ABI_TEST=usb::usbfs::tests::usb_usbfs_abi_ndk_header

"$ROOT/scripts/android-deps.sh"
"$ROOT/scripts/apply-patches.sh"
print_toolchain android-build "$ROOT/tools"
# The commit the app's report names (tools/app/rust/src/report.rs).
ABFS_BUILD=$(build_commit)
if [[ -n "$ABFS_BUILD" ]]; then export ABFS_BUILD; else unset ABFS_BUILD; fi
# cargo_android ARG...: cargo build of the release profile for the tablet.
cargo_android() {
  (cd "$ROOT/tools" && RUSTC_BOOTSTRAP=$ENGINE_RUSTC_BOOTSTRAP \
    cargo build --locked --release --quiet --target aarch64-linux-android "$@")
}
SO=$CARGO_TARGET_DIR/aarch64-linux-android/release/libabfs_android_smoke.so
APP_SO=$CARGO_TARGET_DIR/aarch64-linux-android/release/libabfs_app.so
# The app's library for each APK; the two builds write the same file, so each is copied out.
APP_SO_RELEASE=$APP_OUT/jniLibs/release/arm64-v8a/libabfs_app.so
APP_SO_DEBUG=$APP_OUT/jniLibs/debug/arm64-v8a/libabfs_app.so
mkdir -p "$(dirname "$APP_SO_RELEASE")" "$(dirname "$APP_SO_DEBUG")"
cargo_android -p abfs-android-smoke -p abfs-app
cp "$APP_SO" "$APP_SO_RELEASE"
cargo_android -p abfs-app --features debug-image
cp "$APP_SO" "$APP_SO_DEBUG"

# check_library SO EXPORT...: SO exports every EXPORT and needs only NEEDED_OK.
check_library() {
  local so=$1 exports symbol lib
  local -a needed
  shift
  exports=$("$NDK_BIN/llvm-nm" -D --defined-only "$so")
  for symbol in "$@"; do
    grep -qw "T $symbol" <<< "$exports" ||
      { echo "android-build: FAIL: $so does not export $symbol" >&2; exit 1; }
  done
  mapfile -t needed < <("$NDK_BIN/llvm-readelf" -d "$so" | sed -n 's/.*(NEEDED).*\[\(.*\)\]$/\1/p')
  for lib in "${needed[@]}"; do
    [[ " ${NEEDED_OK[*]} " == *" $lib "* ]] ||
      { echo "android-build: FAIL: $so needs $lib, not in: ${NEEDED_OK[*]}" >&2; exit 1; }
  done
  echo "android-build: $so exports $*, needs ${needed[*]}"
}
check_library "$SO" "${JNI_EXPORTS[@]}"
# The app's screens find every OpenGL ES function through it (tools/app/rust/src/view/gl.rs).
NEEDED_OK+=(libEGL.so)
check_library "$APP_SO_RELEASE" "${APP_EXPORTS[@]}"
check_library "$APP_SO_DEBUG" "${APP_EXPORTS[@]}" "$DEBUG_EXPORT"
if "$NDK_BIN/llvm-nm" -D --defined-only "$APP_SO_RELEASE" | grep -qw "$DEBUG_EXPORT"; then
  echo "android-build: FAIL: the release library $APP_SO_RELEASE exports $DEBUG_EXPORT" >&2; exit 1
fi
grep -qaF "$SCREEN_LINE" "$APP_SO_DEBUG" ||
  { echo "android-build: FAIL: the debug library $APP_SO_DEBUG lacks \"$SCREEN_LINE\"" >&2; exit 1; }
if grep -qaF "$SCREEN_LINE" "$APP_SO_RELEASE"; then
  echo "android-build: FAIL: the release library $APP_SO_RELEASE has \"$SCREEN_LINE\"" >&2; exit 1
fi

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
[[ -f "$ANDROID_SMOKE_APK" ]] || { echo "android-build: FAIL: no APK at $ANDROID_SMOKE_APK" >&2; exit 1; }
echo "android-build: $ANDROID_SMOKE_APK ($(stat -c %s "$ANDROID_SMOKE_APK") bytes)"

# The app: both APKs, then Android lint with Gradle offline: every file lint needs is locked and
# verified like the build's (G16). With --write-locks, lint runs in the first, online run too, so
# its configurations are locked.
app_gradle() {
  "$GRADLE" -q -p "$ROOT/tools/app" --no-daemon --console=plain \
    --project-cache-dir "$APP_OUT/project-cache" -PabfsOut="$APP_OUT" \
    -PabfsMinSdk="$ANDROID_MIN_SDK" -PabfsCompileSdk="$ANDROID_COMPILE_SDK" \
    -PabfsBuildTools="$ANDROID_BUILD_TOOLS" "$@"
}
LINT_TASKS=(lintDebug lintRelease)
app_gradle "${GRADLE_LOCKS[@]}" assembleDebug assembleRelease \
  ${GRADLE_LOCKS[0]:+"${LINT_TASKS[@]}"}
app_gradle --offline "${LINT_TASKS[@]}" ||
  { cat "$APP_OUT/lint.txt" >&2 2>/dev/null; echo "android-build: FAIL: Android lint on tools/app" >&2; exit 1; }
echo "android-build: Android lint on tools/app, offline: $(head -n 1 "$APP_OUT/lint.txt")"

AAPT2=$ANDROID_HOME/build-tools/$ANDROID_BUILD_TOOLS/aapt2
# check_apk APK SO DEBUG: APK carries SO; its manifest protects the provider (MANAGE_DOCUMENTS);
# the debug-only activity is in its manifest and code, and the self-check in its code, exactly when
# DEBUG is yes, and the APK is debuggable exactly then.
check_apk() {
  local apk=$1 so=$2 debug=$3 manifest dex check what has
  [[ -f "$apk" ]] || { echo "android-build: FAIL: no APK at $apk" >&2; exit 1; }
  unzip -p "$apk" lib/arm64-v8a/libabfs_app.so | cmp -s - "$so" ||
    { echo "android-build: FAIL: $apk does not carry $so" >&2; exit 1; }
  manifest=$("$AAPT2" dump xmltree --file AndroidManifest.xml "$apk")
  grep -q 'permission(0x01010006)="android.permission.MANAGE_DOCUMENTS"' <<< "$manifest" ||
    { echo "android-build: FAIL: $apk: the provider is not guarded by MANAGE_DOCUMENTS" >&2; exit 1; }
  dex=$(unzip -p "$apk" 'classes*.dex' | grep -ac "L${DEBUG_CLASS//.//};" || true)
  check=$(unzip -p "$apk" 'classes*.dex' | grep -ac "L${CHECK_CLASS//.//};" || true)
  for what in "manifest:$(grep -c "\"$DEBUG_CLASS\"" <<< "$manifest" || true)" "code:$dex" \
    "self-check code:$check" \
    "debuggable:$(grep -c 'debuggable(0x0101000f)=true' <<< "$manifest" || true)"; do
    has=no; [[ "${what#*:}" -eq 0 ]] || has=yes
    [[ "$has" = "$debug" ]] ||
      { echo "android-build: FAIL: $apk: ${what%%:*} of the debug build: $has, wanted $debug" >&2; exit 1; }
  done
  echo "android-build: $apk ($(stat -c %s "$apk") bytes): its library, the provider guarded, debug-only parts: $debug"
}
check_apk "$APP_APK_DEBUG" "$APP_SO_DEBUG" yes
check_apk "$APP_APK_RELEASE" "$APP_SO_RELEASE" no
