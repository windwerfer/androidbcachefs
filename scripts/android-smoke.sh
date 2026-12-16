#!/bin/bash
# SPDX-License-Identifier: GPL-2.0
# Android smoke test (roadmap goal 3): the walk of the host smoke test, inside an app on the
# owner's tablet over adb. Builds the native library (tools/android-smoke/rust) and the debug APK
# (tools/android-smoke), installs it, streams the smoke-test image into the app's own files
# directory (run-as, no file anywhere else), starts the activity, waits for its result, compares
# it with the image's manifest (the comparison of scripts/host-smoke.sh) and checks that the image
# on the tablet still has the host image's sha256. Fails on any difference, on an error result,
# and when the app dies first (a SIGSYS from the seccomp filter, say) or within SETTLE_S seconds
# after its result. At the end, also after a failure, uninstalls the app, which removes the image
# and the results with it: the tablet is left as it was, unless --keep.
# Log: $ABFS/logs/android-smoke.log (ABFS defaults to /var/tmp/abfs), or $LOG. adb: $ADB or the
# one on PATH, with the server adb finds (docs/android-build.md). Rules: AGENTS.md section 1.
# usage: scripts/android-smoke.sh [--expect MANIFEST] [--keep]
#        (--expect: compare against MANIFEST instead of the image's own, to show that a mismatch
#        fails; --keep: leave the app, its image and its results installed)
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
# shellcheck source=scripts/android-env.sh
. "$ROOT/scripts/android-env.sh"
# shellcheck source=scripts/lib.sh
. "$ROOT/scripts/lib.sh"

IMAGES=$ABFS/images/smoke
OUT=$ABFS/build/android-smoke
LOG=${LOG:-$ABFS/logs/android-smoke.log}
PKG=org.androidbcachefs.smoke
ACTIVITY=$PKG/.SmokeActivity
TAG=abfs-smoke
TIMEOUT_S=180
SETTLE_S=10
EXPECT=
KEEP=0

usage() { echo "usage: scripts/android-smoke.sh [--expect MANIFEST] [--keep]" >&2; exit 2; }
while [ $# -gt 0 ]; do
  case $1 in
    --expect) [ $# -ge 2 ] || usage; EXPECT=$(realpath "$2"); shift 2 ;;
    --keep) KEEP=1; shift ;;
    *) usage ;;
  esac
done

need_adb
mkdir -p "$(dirname "$LOG")" "$OUT"
exec > >(tee "$LOG") 2>&1
echo "android-smoke: $(date -u +%FT%TZ), $(git -C "$ROOT" rev-parse --short HEAD)"

# The image and its manifest: the host smoke test's, made if missing.
IMG=$IMAGES/smoke.img
if [ ! -f "$IMG" ] || [ "$(sha256sum "$IMG" | cut -d' ' -f1)" != "$(cat "$IMAGES/smoke.img.sha256" 2>/dev/null)" ]; then
  "$ROOT/scripts/make-test-image.sh" "$IMAGES"
fi
IMG_SHA=$(cat "$IMAGES/smoke.img.sha256")
EXPECT=${EXPECT:-$IMAGES/smoke.manifest}

# The native library and the APK.
(cd "$ROOT/tools" && RUSTC_BOOTSTRAP=$ENGINE_RUSTC_BOOTSTRAP \
  cargo build --locked --release --quiet --target aarch64-linux-android -p abfs-android-smoke)
mkdir -p "$OUT/jniLibs/arm64-v8a"
cp "$CARGO_TARGET_DIR/aarch64-linux-android/release/libabfs_android_smoke.so" "$OUT/jniLibs/arm64-v8a/"
# shellcheck source=scripts/android-toolchain.sh
. "$ROOT/scripts/android-toolchain.sh"
"$GRADLE" -q -p "$ROOT/tools/android-smoke" --no-daemon --console=plain \
  --project-cache-dir "$OUT/project-cache" -PabfsOut="$OUT" -Pkotlin.project.persistent.dir="$OUT/kotlin" \
  assembleDebug
APK=$OUT/gradle/app/outputs/apk/debug/app-debug.apk

# The device: exactly one, authorized.
devices=$("$ADB" devices | sed '1d;/^$/d')
if [ "$(grep -c . <<<"$devices")" -ne 1 ] || ! grep -q $'\tdevice$' <<<"$devices"; then
  printf '%s\n' "$devices"
  echo "android-smoke: FAIL: need exactly one authorized device on adb, have the above" >&2
  exit 1
fi
SERIAL=${devices%%$'\t'*}
export ANDROID_SERIAL=$SERIAL
echo "android-smoke: device $SERIAL: $("$ADB" shell getprop ro.product.model)," \
  "Android $("$ADB" shell getprop ro.build.version.release)" \
  "(API $("$ADB" shell getprop ro.build.version.sdk)), $("$ADB" shell getprop ro.product.cpu.abi)"

# On the tablet: only the app, and only its own files directory (AGENTS.md section 1). Uninstalling
# it removes everything the script put there.
cleanup() {
  if [ "$KEEP" -eq 1 ]; then
    echo "android-smoke: $PKG left installed (--keep); remove it with: adb uninstall $PKG"
  elif "$ADB" uninstall "$PKG" > /dev/null; then
    echo "android-smoke: $PKG uninstalled, with its image and results"
  else
    echo "android-smoke: FAIL: could not uninstall $PKG; remove it with: adb uninstall $PKG"
    exit 1
  fi
}
trap cleanup EXIT
"$ADB" install -r "$APK" > /dev/null
"$ADB" shell am force-stop "$PKG"
as_app() { "$ADB" shell run-as "$PKG" "$@"; }
device_sha() { as_app sha256sum files/smoke.img | cut -d' ' -f1; }
as_app mkdir -p files
if ! as_app ls files | grep -qx smoke.img || [ "$(device_sha)" != "$IMG_SHA" ]; then
  # One string: the device's shell splits it, and the redirection must happen as the app. `shell -T`
  # (shell protocol, no pty) passes the bytes as they are and waits for the command after EOF;
  # `exec-in` ends the session at EOF, before the mv (docs/pitfalls.md).
  "$ADB" shell -T "run-as $PKG sh -c 'cat > files/smoke.img.tmp && mv files/smoke.img.tmp files/smoke.img'" < "$IMG"
fi
[ "$(device_sha)" = "$IMG_SHA" ] || { echo "android-smoke: FAIL: the image on the tablet is not the host's" >&2; exit 1; }
echo "android-smoke: image in the app's files directory, sha256 $IMG_SHA"
as_app rm -f files/result.manifest files/result.error

fail=0
problem() { echo "android-smoke: FAIL: $*"; fail=1; }

# The device's own clock, so that an older run's lines are not taken for this one's.
since=$("$ADB" shell "date '+%m-%d %H:%M:%S.000'")
"$ADB" shell am start -W -n "$ACTIVITY" > /dev/null
pid=$("$ADB" shell pidof "$PKG" || true)
result=
for _ in $(seq "$TIMEOUT_S"); do
  listing=$(as_app ls files)
  if grep -qx 'result.manifest' <<<"$listing"; then result=result.manifest; break; fi
  if grep -qx 'result.error' <<<"$listing"; then result=result.error; break; fi
  if [ -z "$("$ADB" shell pidof "$PKG" || true)" ]; then break; fi
  sleep 1
done
# The engine's threads go on after the result (the RCU thread, the shrinkers): the app must still
# be alive a while later, or its crash would be missed.
if [ -n "$result" ]; then
  sleep "$SETTLE_S"
  [ "$("$ADB" shell pidof "$PKG" || true)" = "$pid" ] ||
    problem "the app is gone ${SETTLE_S} s after its result (pid ${pid:-unknown})"
fi

# A crash shows in the crash buffer (a fatal signal, SIGSYS is 31; an uncaught exception), logged
# by the app's own process, or by crash_dump naming the package; or as a death before a result.
if [ -n "$pid" ]; then
  crashes=$("$ADB" logcat -d -b crash -T "$since" --pid="$pid")
else
  crashes=$("$ADB" logcat -d -b crash -T "$since" | grep -F "$PKG" || true)
fi
if [ -n "$crashes" ]; then
  sed 's/^/  crash: /' <<<"$crashes"
  problem "the app crashed (pid ${pid:-unknown})"
fi
"$ADB" logcat -d -v raw -T "$since" -s "$TAG" | sed 's/^/  logcat: /'

mkdir -p "$OUT/result"
rm -f "$OUT/result/"*
case $result in
  result.manifest)
    "$ADB" exec-out run-as "$PKG" cat files/result.manifest > "$OUT/result/manifest"
    compare_manifest android-smoke "$EXPECT" "$OUT/result/manifest" ||
      problem "what the engine read on the tablet differs from $EXPECT" ;;
  result.error)
    problem "the app reported an error: $("$ADB" exec-out run-as "$PKG" cat files/result.error)" ;;
  *)
    problem "no result from the app within $TIMEOUT_S s (running: $("$ADB" shell pidof "$PKG" || echo no))" ;;
esac

after=$(device_sha)
if [ "$after" = "$IMG_SHA" ]; then
  echo "android-smoke: ok: image on the tablet unchanged, sha256 $after"
else
  problem "image on the tablet changed: sha256 $IMG_SHA before, $after after"
fi

if [ "$fail" -ne 0 ]; then
  echo "android-smoke: FAILED (log $LOG)"
  exit 1
fi
echo "android-smoke: passed (log $LOG)"
