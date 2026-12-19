#!/bin/bash
# SPDX-License-Identifier: GPL-2.0-only
# Build the seccomp probe as an APK without Java code, run it on the device,
# print what it logged and uninstall it. The JDK and the SDK's build-tools and platform are
# android-toolchain.sh's (pinned, in $ABFS/toolchain); nothing is installed on the host.
# adb: $ADB or the one on PATH, with the server adb finds (docs/android-build.md).
# usage: [ADB=adb] [ANDROID_SERIAL=...] scripts/seccomp-probe-app.sh
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
[ $# -eq 0 ] || { echo "usage: [ADB=adb] [ANDROID_SERIAL=...] scripts/seccomp-probe-app.sh" >&2; exit 2; }
# shellcheck source=scripts/android-env.sh
. "$ROOT/scripts/android-env.sh"
# shellcheck source=scripts/android-toolchain.sh
. "$ROOT/scripts/android-toolchain.sh"

need_adb
PKG=org.abfs.seccompprobe
SRC=$ROOT/tools/seccomp-probe
OUT=$ABFS/build/seccomp-probe-app
TOOLS=$ANDROID_HOME/build-tools/$ANDROID_BUILD_TOOLS
ANDROID_JAR=$ANDROID_HOME/platforms/android-$ANDROID_COMPILE_SDK/android.jar
JDK_BIN=$JAVA_HOME/bin
# How long the probe may take on the device, in seconds.
WAIT_S=30

rm -rf "$OUT"
mkdir -p "$OUT/lib/arm64-v8a"
"$CC_aarch64_linux_android" -O2 -Wall -Wextra -Werror -fPIC -shared -DPROBE_LIBRARY \
  -Wl,-z,defs -Wl,-soname,libprobe.so -o "$OUT/lib/arm64-v8a/libprobe.so" \
  "$SRC/probe.c" "$SRC/app/main.c" -llog -landroid

"$TOOLS/aapt2" link -o "$OUT/unaligned.apk" -I "$ANDROID_JAR" --manifest "$SRC/app/AndroidManifest.xml" \
  --min-sdk-version "$ANDROID_MIN_SDK" --target-sdk-version "$ANDROID_COMPILE_SDK"
(cd "$OUT" && zip -q unaligned.apk lib/arm64-v8a/libprobe.so)
"$TOOLS/zipalign" -f 4 "$OUT/unaligned.apk" "$OUT/probe.apk"

# A throwaway debug key with the usual debug password; it protects nothing.
KEY=$ABFS/build/seccomp-probe-debug.keystore
[ -f "$KEY" ] || "$JDK_BIN/keytool" -genkeypair -keystore "$KEY" -storepass android -keypass android \
  -alias debug -keyalg RSA -keysize 2048 -validity 10000 -dname CN=debug
"$JDK_BIN/java" -jar "$TOOLS/lib/apksigner.jar" sign --ks "$KEY" --ks-pass pass:android "$OUT/probe.apk"

trap '"$ADB" uninstall "$PKG" || echo "seccomp-probe-app: warning: could not uninstall $PKG" >&2' EXIT
"$ADB" install -r "$OUT/probe.apk"
# The device's own clock, so that an older run's lines are not taken for this one's.
since=$("$ADB" shell "date '+%m-%d %H:%M:%S.000'")
"$ADB" shell am start -W -n "$PKG/android.app.NativeActivity"
for _ in $(seq "$WAIT_S"); do
  log=$("$ADB" logcat -d -v raw -T "$since" -s abfs-probe)
  if grep -q '^# done' <<<"$log"; then
    echo "$log"
    exit 0
  fi
  sleep 1
done
echo "$log"
echo "the probe did not finish in $WAIT_S seconds" >&2
exit 1
