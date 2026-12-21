#!/bin/bash
# SPDX-License-Identifier: GPL-2.0-only
# USB smoke test (plan-goal5 S5): the smoke app's USB mode reads the owner's test stick (decision
# E12, made as docs/usb-stick.md says) through the engine on the owner's tablet, adb over Wi-Fi.
# Only with the owner present (AGENTS.md sections 1.2-1.3): the owner plugs the stick, taps
# "Allow" in Android's permission dialog and, in the unplug phase, pulls the stick. The app only
# reads the stick (the command allow-list); nothing is pushed to the tablet but the APK.
#   --phase walk:   the stick walked through the engine; the manifest must equal the stick's
#                   (EXPECT); the app alive SETTLE_S seconds after its result, no crash. With a
#                   terminal, first asks the owner to plug the stick in, to record what Android
#                   does then (G30).
#   --phase unplug: a walk repeated UNPLUG_WALKS times; once the stick is open the owner pulls it;
#                   the app must report a clean error from a walk (result.error), stay alive and
#                   not crash. Prints the error, the errno usbfs gave and the time to the error
#                   (G24).
#   --phase both:   walk, then unplug (the default).
# Builds the APK (scripts/android-build.sh), installs it, and at the end, also after a failure,
# uninstalls it, which removes its results: the tablet is left as it was, unless --keep.
# --no-install: neither builds nor installs; the app the owner installed (over USB: an install over
# Wi-Fi adb drops on the tablet) is used and kept, and only its results are removed at the end.
# Log: $ABFS/logs/usb-smoke.log (ABFS defaults to /var/tmp/abfs), or $LOG. adb: $ADB, the one on
# PATH, or $HOME/.local/android/platform-tools/adb; the device: --serial, $ANDROID_SERIAL, or the
# one authorized device `adb devices` lists (docs/android-build.md).
# usage: scripts/usb-smoke.sh [--phase walk|unplug|both] [--serial ID] [--walks N]
#                             [--expect MANIFEST] [--keep] [--no-install]
#        (--walks: the walk phase's walks, default 1; --expect: compare against MANIFEST instead
#        of the stick's; --keep: leave the app and its results installed)
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
# shellcheck source=scripts/android-env.sh
. "$ROOT/scripts/android-env.sh"

LOG=${LOG:-$ABFS/logs/usb-smoke.log}
OUT=$ANDROID_SMOKE_OUT/usb
PKG=org.androidbcachefs.smoke
ACTIVITY=$PKG/.SmokeActivity
# The library's logcat TAG (tools/android-smoke/rust/src/lib.rs).
TAG=abfs-smoke
# What scripts/make-test-image.sh --kind usb-stick wrote, the tree on the stick (docs/usb-stick.md).
STICK_MANIFEST=$ABFS/images/usb-stick/usb-stick.manifest
# The budget for a result: the owner's tap on "Allow" and a walk of the stick.
TIMEOUT_S=600
# How long the app must stay alive after its result.
SETTLE_S=10
# The unplug phase's walks: enough that the stick is still being read when the owner pulls it.
UNPLUG_WALKS=1000
# How long the unplug phase waits for the stick to be open before it gives up.
OPEN_TIMEOUT_S=300
# What Android logs about a plugged or pulled disk (G30), besides the app's own tag.
SYSTEM_TAGS=(vold StorageManagerService UsbHostManager UsbDeviceManager MediaProvider)
PHASE=both
SERIAL=${ANDROID_SERIAL-}
WALKS=1
EXPECT=
KEEP=0
INSTALL=1

usage() {
  echo "usage: scripts/usb-smoke.sh [--phase walk|unplug|both] [--serial ID] [--walks N] [--expect MANIFEST] [--keep] [--no-install]" >&2
  exit 2
}
while [[ $# -gt 0 ]]; do
  case $1 in
    --phase) [[ $# -ge 2 ]] || usage; PHASE=$2; shift 2 ;;
    --serial) [[ $# -ge 2 ]] || usage; SERIAL=$2; shift 2 ;;
    --walks) [[ $# -ge 2 ]] || usage; WALKS=$2; shift 2 ;;
    --expect) [[ $# -ge 2 ]] || usage; EXPECT=$(realpath "$2"); shift 2 ;;
    --keep) KEEP=1; shift ;;
    --no-install) INSTALL=0; shift ;;
    *) usage ;;
  esac
done
case $PHASE in walk|unplug|both) ;; *) usage ;; esac
[[ $WALKS =~ ^[1-9][0-9]{0,5}$ ]] || { echo "usb-smoke: --walks takes 1 to 999999, not $WALKS" >&2; exit 2; }
EXPECT=${EXPECT:-$STICK_MANIFEST}
[[ -f "$EXPECT" ]] || {
  echo "usb-smoke: no $EXPECT: run scripts/make-test-image.sh --kind usb-stick (docs/usb-stick.md)" >&2
  exit 1
}

if [[ -z "${ADB-}" ]] && ! command -v adb > /dev/null; then
  ADB=$HOME/.local/android/platform-tools/adb
  [[ -x "$ADB" ]] || { echo "usb-smoke: no adb on PATH and none at $ADB" >&2; exit 1; }
fi
need_adb
mkdir -p "$(dirname "$LOG")" "$OUT"
exec > >(tee "$LOG") 2>&1
echo "usb-smoke: $(date -u +%FT%TZ), $(git -C "$ROOT" rev-parse --short HEAD), phase $PHASE"

# A terminal to ask the owner on; without one, the prompts are only printed.
TTY=0
if [[ -t 0 ]] && [[ -r /dev/tty ]]; then TTY=1; fi
say() { echo "usb-smoke: >>> OWNER: $*"; }
ask() {
  say "$*"
  if [[ "$TTY" -eq 1 ]]; then read -r -p "usb-smoke: press Enter to go on " < /dev/tty; fi
}

# The device: the one asked for, or exactly one authorized one.
if [[ -z "$SERIAL" ]]; then
  devices=$("$ADB" devices | sed '1d;/^$/d')
  if [[ "$(grep -c . <<<"$devices")" -ne 1 ]] || ! grep -q $'\tdevice$' <<<"$devices"; then
    printf '%s\n' "$devices"
    echo "usb-smoke: FAIL: need exactly one authorized device on adb, or --serial; have the above" >&2
    exit 1
  fi
  SERIAL=${devices%%$'\t'*}
fi
export ANDROID_SERIAL=$SERIAL
"$ADB" get-state > /dev/null || { echo "usb-smoke: FAIL: device $SERIAL is not reachable" >&2; exit 1; }
echo "usb-smoke: device $SERIAL: $("$ADB" shell getprop ro.product.model)," \
  "Android $("$ADB" shell getprop ro.build.version.release)" \
  "(API $("$ADB" shell getprop ro.build.version.sdk)), $("$ADB" shell getprop ro.product.cpu.abi)"

as_app() { "$ADB" shell run-as "$PKG" "$@"; }

cleanup() {
  if [[ "$INSTALL" -eq 0 ]]; then
    if [[ "$KEEP" -eq 1 ]]; then
      echo "usb-smoke: $PKG and its results left on the tablet (--no-install --keep)"
    elif as_app rm -f files/result.manifest files/result.error; then
      echo "usb-smoke: $PKG left installed (--no-install), its results removed"
    else
      echo "usb-smoke: FAIL: could not remove the results of $PKG"
      exit 1
    fi
  elif [[ "$KEEP" -eq 1 ]]; then
    echo "usb-smoke: $PKG left installed (--keep); remove it with: adb uninstall $PKG"
  elif "$ADB" uninstall "$PKG" > /dev/null; then
    echo "usb-smoke: $PKG uninstalled, with its results"
  else
    echo "usb-smoke: FAIL: could not uninstall $PKG; remove it with: adb uninstall $PKG"
    exit 1
  fi
}
if [[ "$INSTALL" -eq 1 ]]; then
  "$ROOT/scripts/android-build.sh"
  trap cleanup EXIT
  "$ADB" install -r "$ANDROID_SMOKE_APK" > /dev/null
else
  # Into a variable first: grep -q may stop reading early, and pipefail would count that.
  installed=$("$ADB" shell pm path "$PKG" || true)
  grep -q '^package:' <<<"$installed" || {
    echo "usb-smoke: FAIL: --no-install, but $PKG is not installed: install the APK over USB," \
      "adb install -r $ANDROID_SMOKE_APK" >&2
    exit 1
  }
  echo "usb-smoke: --no-install: using the installed $PKG ($("$ADB" shell dumpsys package "$PKG" |
    sed -n '/lastUpdateTime=/{s/^ *lastUpdateTime=//;s/\r$//;p;q}'), last updated)"
  trap cleanup EXIT
fi
app_pid() { "$ADB" shell pidof "$PKG" || true; }
device_now() { "$ADB" shell "date '+%m-%d %H:%M:%S.000'"; }

fail=0
problem() { echo "usb-smoke: FAIL: $*"; fail=1; }

# What Android said about disks and USB since @1 (device time), and its view of disks now (G30).
system_view() {
  echo "usb-smoke: G30: system log since $1:"
  "$ADB" logcat -d -v brief -T "$1" -s "${SYSTEM_TAGS[@]}" | sed '/^-----/d;s/^/  system: /'
  echo "usb-smoke: G30: sm list-disks: $("$ADB" shell sm list-disks 2>&1 | tr '\n' ' ')"
  echo "usb-smoke: G30: sm list-volumes all:"
  "$ADB" shell sm list-volumes all 2>&1 | sed 's/^/  volume: /'
}

# Start the app in USB mode for @1 walks, after the old results are removed; sets since and pid.
start_usb() {
  "$ADB" shell am force-stop "$PKG"
  as_app mkdir -p files
  as_app rm -f files/result.manifest files/result.error
  since=$(device_now)
  "$ADB" shell am start -W -n "$ACTIVITY" --es mode usb --ei walks "$1" > /dev/null
  pid=$(app_pid)
}

# The app's lines since $since.
app_log() { "$ADB" logcat -d -v raw -T "$since" -s "$TAG" | sed '/^-----/d'; }

# Wait up to @1 seconds for a result; sets result (empty: none, the app died or time ran out).
wait_result() {
  result=
  local listing
  for _ in $(seq "$1"); do
    listing=$(as_app ls files)
    if grep -qx 'result.manifest' <<<"$listing"; then result=result.manifest; return; fi
    if grep -qx 'result.error' <<<"$listing"; then result=result.error; return; fi
    if [[ -z "$(app_pid)" ]]; then return; fi
    sleep 1
  done
}

# After a result: the app still alive SETTLE_S later, no crash since $since; its log printed.
check_alive() {
  if [[ -n "$result" ]]; then
    sleep "$SETTLE_S"
    [[ "$(app_pid)" = "$pid" ]] ||
      problem "the app is gone ${SETTLE_S} s after its result (pid ${pid:-unknown})"
  fi
  local crashes
  if [[ -n "$pid" ]]; then
    crashes=$("$ADB" logcat -d -b crash -T "$since" --pid="$pid")
  else
    crashes=$("$ADB" logcat -d -b crash -T "$since" | grep -F "$PKG" || true)
  fi
  crashes=$(sed '/^-----/d' <<<"$crashes")
  if [[ -n "$crashes" ]]; then
    printf '%s\n' "$crashes" | sed 's/^/  crash: /'
    problem "the app crashed (pid ${pid:-unknown})"
  fi
  app_log | sed 's/^/  logcat: /'
}

# The facts G24 asks for, from the app's log: the ioctls the app may make, the driver, the disk.
g24_summary() {
  local lines
  lines=$(app_log)
  if grep -q 'USB interface .* claimed' <<<"$lines"; then
    echo "usb-smoke: G24: descriptors read, kernel driver unbound and interface claimed by the app's own ioctls"
  fi
  grep -E 'blocks of [0-9]+ bytes, LUN|open in|: walk [0-9]+ of|device gone|access refused|cannot be|claimed' <<<"$lines" |
    sed 's/^/usb-smoke: G24: /' || true
}

phase_walk() {
  echo "usb-smoke: == phase walk =="
  local plugged
  plugged=$(device_now)
  if [[ "$TTY" -eq 1 ]]; then
    ask "unplug the stick if it is in, then plug it in (OTG adapter). If Android offers to set up" \
      "or format it, dismiss it, never accept (G30); note what the screen shows."
  else
    say "no terminal: the stick is taken as plugged in already"
  fi
  system_view "$plugged"
  start_usb "$WALKS"
  say "tap \"Allow\" in the permission dialog for the USB device on the tablet"
  wait_result "$TIMEOUT_S"
  check_alive
  g24_summary
  rm -f "$OUT/manifest" "$OUT/manifest.diff"
  case $result in
    result.manifest)
      "$ADB" exec-out run-as "$PKG" cat files/result.manifest > "$OUT/manifest"
      compare_manifest usb-smoke "$EXPECT" "$OUT/manifest" ||
        problem "what the engine read from the stick differs from $EXPECT" ;;
    result.error)
      problem "the app reported an error: $("$ADB" exec-out run-as "$PKG" cat files/result.error)" ;;
    *)
      problem "no result from the app within $TIMEOUT_S s (running: $(app_pid | grep . || echo no))" ;;
  esac
}

phase_unplug() {
  echo "usb-smoke: == phase unplug =="
  [[ "$PHASE" = both ]] || say "the stick must be plugged in"
  start_usb "$UNPLUG_WALKS"
  say "tap \"Allow\" if the permission dialog shows"
  local opened=0
  for _ in $(seq "$OPEN_TIMEOUT_S"); do
    # Into a variable first: grep -q may stop reading early, and pipefail would count that.
    if grep -q ': open in ' <<<"$(app_log)"; then opened=1; break; fi
    if grep -qx 'result.error' <<<"$(as_app ls files)"; then break; fi
    sleep 1
  done
  if [[ "$opened" -ne 1 ]]; then
    problem "the stick was not opened within $OPEN_TIMEOUT_S s"
    { as_app cat files/result.error 2>/dev/null || true; } | sed 's/^/  result.error: /'
    app_log | sed 's/^/  logcat: /'
    return
  fi
  local pulled
  pulled=$(device_now)
  local t0=$SECONDS
  say "UNPLUG THE STICK NOW (it is being read)"
  wait_result "$TIMEOUT_S"
  local waited=$((SECONDS - t0))
  check_alive
  g24_summary
  system_view "$pulled"
  case $result in
    result.error)
      local error
      error=$("$ADB" exec-out run-as "$PKG" cat files/result.error)
      echo "usb-smoke: G24: result.error ${waited} s after the prompt: $error"
      if grep -qE '^engine: walk [0-9]+ of [0-9]+, failed after ' <<<"$error"; then
        echo "usb-smoke: ok: a walk ended in a clean error"
      else
        problem "the error is not a walk's: $error"
      fi ;;
    result.manifest)
      problem "all $UNPLUG_WALKS walks finished: the stick was not pulled while being read" ;;
    *)
      problem "no result within $TIMEOUT_S s of the prompt (running: $(app_pid | grep . || echo no))" ;;
  esac
}

case $PHASE in
  walk) phase_walk ;;
  unplug) phase_unplug ;;
  both)
    phase_walk
    if [[ "$fail" -eq 0 ]]; then
      [[ "$TTY" -eq 0 ]] || ask "the unplug phase is next: keep the stick plugged in"
      phase_unplug
    fi ;;
esac

if [[ "$fail" -ne 0 ]]; then
  echo "usb-smoke: FAILED (log $LOG)"
  exit 1
fi
echo "usb-smoke: passed (log $LOG)"
