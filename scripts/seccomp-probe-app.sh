#!/bin/bash
# SPDX-License-Identifier: GPL-2.0
# Build the seccomp probe as an APK without Java code, run it on the device,
# print what it logged and uninstall it. The JRE and the Android SDK parts are
# downloaded into $ABFS/sdk; nothing is installed on the host.
# usage: [ADB=adb] [ANDROID_SERIAL=...] scripts/seccomp-probe-app.sh
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
# shellcheck source=scripts/android-env.sh
. "$ROOT/scripts/android-env.sh"

ADB=${ADB:-$HOME/.local/android/platform-tools/adb}
export ADB_SERVER_SOCKET=${ADB_SERVER_SOCKET:-tcp:host.containers.internal:5037}
PKG=org.abfs.seccompprobe
SRC=$ROOT/tools/seccomp-probe
OUT=$ABFS/build/seccomp-probe-app
SDK=$ABFS/sdk
DL=$ABFS/dl
mkdir -p "$SDK" "$DL"

# fetch URL SHA256 NAME: download, check and unpack into $SDK/NAME.
fetch() {
  local file=$DL/${1##*/} tmp=$SDK/$3.tmp
  [ -d "$SDK/$3" ] && return
  if ! echo "$2  $file" | sha256sum -c --status 2>/dev/null; then
    curl -sSfL -o "$file" "$1"
    echo "$2  $file" | sha256sum -c --quiet
  fi
  rm -rf "$tmp"
  mkdir "$tmp"
  case $file in
    *.zip) unzip -q "$file" -d "$tmp" ;;
    *)     tar xf "$file" -C "$tmp" ;;
  esac
  mv "$tmp" "$SDK/$3"
}

fetch https://dl.google.com/android/repository/build-tools_r36_linux.zip \
  5d9ac77fb6ff43d9da518a337b4fcf8f9097113df531d99ccefe80ef7ce8250b build-tools-36
fetch https://dl.google.com/android/repository/platform-36_r02.zip \
  37607369a28c5b640b3a7998868d45898ebcb777565a0e85f9acf36f29631d2e platform-36
fetch https://github.com/adoptium/temurin21-binaries/releases/download/jdk-21.0.13.1%2B2/OpenJDK21U-jre_x64_linux_hotspot_21.0.13.1_2.tar.gz \
  18f44fab9065217f3ba61d0eef8a7b5f3c3713aa7293001b0d4ac10ede3850f0 jre-21
TOOLS=$SDK/build-tools-36/android-16
ANDROID_JAR=$SDK/platform-36/android-36/android.jar
JRE=$(echo "$SDK"/jre-21/*/bin)

rm -rf "$OUT"
mkdir -p "$OUT/lib/arm64-v8a"
"$CC_aarch64_linux_android" -O2 -Wall -Wextra -Werror -fPIC -shared -DPROBE_LIBRARY \
  -Wl,-z,defs -Wl,-soname,libprobe.so -o "$OUT/lib/arm64-v8a/libprobe.so" \
  "$SRC/probe.c" "$SRC/app/main.c" -llog -landroid

"$TOOLS/aapt2" link -o "$OUT/unaligned.apk" -I "$ANDROID_JAR" --manifest "$SRC/app/AndroidManifest.xml"
(cd "$OUT" && zip -q unaligned.apk lib/arm64-v8a/libprobe.so)
"$TOOLS/zipalign" -f 4 "$OUT/unaligned.apk" "$OUT/probe.apk"

# A throwaway debug key with the usual debug password; it protects nothing.
KEY=$SDK/debug.keystore
[ -f "$KEY" ] || "$JRE/keytool" -genkeypair -keystore "$KEY" -storepass android -keypass android \
  -alias debug -keyalg RSA -keysize 2048 -validity 10000 -dname CN=debug 2>/dev/null
"$JRE/java" -jar "$TOOLS/lib/apksigner.jar" sign --ks "$KEY" --ks-pass pass:android "$OUT/probe.apk"

trap '"$ADB" uninstall "$PKG"' EXIT
"$ADB" install -r "$OUT/probe.apk"
# The device's own clock, so that an older run's lines are not taken for this one's.
since=$("$ADB" shell "date '+%m-%d %H:%M:%S.000'")
"$ADB" shell am start -W -n "$PKG/android.app.NativeActivity"
for _ in $(seq 30); do
  log=$("$ADB" logcat -d -v raw -T "$since" -s abfs-probe)
  if grep -q '^# done' <<<"$log"; then
    echo "$log"
    exit 0
  fi
  sleep 1
done
echo "$log"
echo "the probe did not finish in 30 seconds" >&2
exit 1
