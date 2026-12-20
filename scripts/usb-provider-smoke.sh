#!/bin/bash
# SPDX-License-Identifier: GPL-2.0-only
# Provider smoke test (plan-goal5 S9): the app's DocumentsProvider (tools/app, debug APK) on the
# owner's tablet, adb over Wi-Fi.
#   --phase image:  no owner (decision E11): smoke.img pushed into the app's files directory
#                   (run-as, as android-smoke.sh pushes it), DebugImageActivity started (DUMP:
#                   the shell has it), the image's root opened (the app's log), the app alive
#                   SETTLE_S seconds later and no crash, then the provider asked; at the end the
#                   image removed. EXPECT defaults to the smoke image's manifest.
#   --phase walk:   owner present (AGENTS.md sections 1.2-1.3, E12): the owner plugs the stick and
#                   taps "Allow"; the stick's root opened (the app's log), the app alive, no crash,
#                   then the provider asked. EXPECT defaults to the stick's manifest.
#   --phase unplug: owner present, the stick open (else the app is started to open it): the owner
#                   pulls the stick; its root must be closed (the app's log), the app alive and no
#                   crash; the errors of the pull printed (docs/probes/usb.md: EPROTO, ENODEV).
#   --phase both:   walk, then unplug (the default).
# The provider is guarded by MANAGE_DOCUMENTS, which adb's shell lacks on Android 16 (measured
# 2026-12-20, docs/probes/provider.md): `content query` and `content read` are refused, so the
# walk, the reads hashed against EXPECT and the refusal of mode "w" cannot run from the shell. The
# script asks once and records the refusal; with a terminal, the owner checks by hand in the
# system file picker instead (plan-goal5 3.2) and answers. Exit 0: passed; 1: failed; 3: the
# provider not checked (refused, and nobody checked by hand).
# Builds the APKs (scripts/android-build.sh), installs the debug one, and at the end, also after a
# failure, uninstalls it: the tablet is left as it was, unless --keep. --no-install: neither builds
# nor installs; the installed app is used and kept, and only what the script pushed is removed.
# Log: $ABFS/logs/usb-provider-smoke.log (ABFS defaults to /var/tmp/abfs), or $LOG. adb: $ADB, the
# one on PATH, or $HOME/.local/android/platform-tools/adb; the device: --serial, $ANDROID_SERIAL, or
# the one authorized device `adb devices` lists (docs/android-build.md).
# usage: scripts/usb-provider-smoke.sh [--phase image|walk|unplug|both] [--serial ID]
#                                      [--expect MANIFEST] [--keep] [--no-install]
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
# shellcheck source=scripts/android-env.sh
. "$ROOT/scripts/android-env.sh"

LOG=${LOG:-$ABFS/logs/usb-provider-smoke.log}
PKG=org.androidbcachefs
AUTHORITY=org.androidbcachefs.documents
# The library's logcat tag (tools/app/rust/src/jni.rs).
TAG=abfs
IMAGE=$ABFS/images/smoke/smoke.img
IMAGE_MANIFEST=$ABFS/images/smoke/smoke.manifest
STICK_MANIFEST=$ABFS/images/usb-stick/usb-stick.manifest
# The budget for an image's open.
IMAGE_TIMEOUT_S=120
# The budget for the stick's open (the owner's tap on "Allow") and for its close after the prompt.
TIMEOUT_S=600
# How long the app must stay alive after an open or a close.
SETTLE_S=10
PHASE=
SERIAL=${ANDROID_SERIAL-}
EXPECT=
KEEP=0
INSTALL=1

usage() {
  echo "usage: scripts/usb-provider-smoke.sh [--phase image|walk|unplug|both] [--serial ID] [--expect MANIFEST] [--keep] [--no-install]" >&2
  exit 2
}
while [ $# -gt 0 ]; do
  case $1 in
    --phase) [ $# -ge 2 ] || usage; PHASE=$2; shift 2 ;;
    --serial) [ $# -ge 2 ] || usage; SERIAL=$2; shift 2 ;;
    --expect) [ $# -ge 2 ] || usage; EXPECT=$(realpath "$2"); shift 2 ;;
    --keep) KEEP=1; shift ;;
    --no-install) INSTALL=0; shift ;;
    *) usage ;;
  esac
done
PHASE=${PHASE:-both}
case $PHASE in
  image) EXPECT=${EXPECT:-$IMAGE_MANIFEST} ;;
  walk|unplug|both) EXPECT=${EXPECT:-$STICK_MANIFEST} ;;
  *) usage ;;
esac
[ -f "$EXPECT" ] || {
  echo "usb-provider-smoke: no $EXPECT: run scripts/make-test-image.sh (docs/contracts/test-images.md)" >&2
  exit 1
}
if [ "$PHASE" = image ] && ! [ -f "$IMAGE" ]; then
  echo "usb-provider-smoke: no $IMAGE: run scripts/make-test-image.sh" >&2
  exit 1
fi

if [ -z "${ADB-}" ] && ! command -v adb > /dev/null; then
  ADB=$HOME/.local/android/platform-tools/adb
  [ -x "$ADB" ] || { echo "usb-provider-smoke: no adb on PATH and none at $ADB" >&2; exit 1; }
fi
need_adb
mkdir -p "$(dirname "$LOG")"
exec > >(tee "$LOG") 2>&1
echo "usb-provider-smoke: $(date -u +%FT%TZ), $(git -C "$ROOT" rev-parse --short HEAD), phase $PHASE"

TTY=0
if [ -t 0 ] && [ -r /dev/tty ]; then TTY=1; fi
say() { echo "usb-provider-smoke: >>> OWNER: $*"; }
ask() {
  say "$*"
  if [ "$TTY" -eq 1 ]; then read -r -p "usb-provider-smoke: press Enter to go on " < /dev/tty; fi
}
# The owner's yes or no to @*; fails on anything but y.
confirm() {
  local answer
  say "$*"
  read -r -p "usb-provider-smoke: y or n: " answer < /dev/tty
  [ "$answer" = y ]
}

if [ -z "$SERIAL" ]; then
  devices=$("$ADB" devices | sed '1d;/^$/d')
  if [ "$(grep -c . <<<"$devices")" -ne 1 ] || ! grep -q $'\tdevice$' <<<"$devices"; then
    printf '%s\n' "$devices"
    echo "usb-provider-smoke: FAIL: need exactly one authorized device on adb, or --serial; have the above" >&2
    exit 1
  fi
  SERIAL=${devices%%$'\t'*}
fi
export ANDROID_SERIAL=$SERIAL
"$ADB" get-state > /dev/null || { echo "usb-provider-smoke: FAIL: device $SERIAL is not reachable" >&2; exit 1; }
echo "usb-provider-smoke: device $SERIAL: $("$ADB" shell getprop ro.product.model)," \
  "Android $("$ADB" shell getprop ro.build.version.release)" \
  "(API $("$ADB" shell getprop ro.build.version.sdk))"

as_app() { "$ADB" shell run-as "$PKG" "$@"; }

PUSHED=0
cleanup() {
  local status=0
  if [ "$PUSHED" -eq 1 ] && [ "$KEEP" -eq 0 ]; then
    "$ADB" shell am force-stop "$PKG" || status=1
    as_app rm -f files/smoke.img || status=1
    if grep -qx smoke.img <<<"$(as_app ls files)"; then status=1; fi
    if [ "$status" -eq 0 ]; then
      echo "usb-provider-smoke: the image root closed (app stopped), smoke.img removed"
    else
      echo "usb-provider-smoke: FAIL: could not remove files/smoke.img of $PKG"
    fi
  fi
  if [ "$INSTALL" -eq 0 ] || [ "$KEEP" -eq 1 ]; then
    echo "usb-provider-smoke: $PKG left installed"
  elif "$ADB" uninstall "$PKG" > /dev/null; then
    echo "usb-provider-smoke: $PKG uninstalled"
  else
    echo "usb-provider-smoke: FAIL: could not uninstall $PKG; remove it with: adb uninstall $PKG"
    status=1
  fi
  [ "$status" -eq 0 ] || exit 1
}
if [ "$INSTALL" -eq 1 ]; then
  "$ROOT/scripts/android-build.sh"
  trap cleanup EXIT
  "$ADB" install -r "$APP_APK_DEBUG" > /dev/null
else
  installed=$("$ADB" shell pm path "$PKG" || true)
  grep -q '^package:' <<<"$installed" || {
    echo "usb-provider-smoke: FAIL: --no-install, but $PKG is not installed: adb install -r $APP_APK_DEBUG" >&2
    exit 1
  }
  echo "usb-provider-smoke: --no-install: using the installed $PKG ($("$ADB" shell dumpsys package "$PKG" |
    sed -n '/lastUpdateTime=/{s/^ *lastUpdateTime=//;s/\r$//;p;q}'), last updated)"
  trap cleanup EXIT
fi
app_pid() { "$ADB" shell pidof "$PKG" || true; }
device_now() { "$ADB" shell "date '+%m-%d %H:%M:%S.000'"; }

fail=0
unchecked=0
problem() { echo "usb-provider-smoke: FAIL: $*"; fail=1; }

# The app's lines since @1 (device time).
app_log() { "$ADB" logcat -d -v brief -T "$1" -s "$TAG" | sed '/^-----/d'; }

# Wait up to @2 seconds from @1 (device time) for a log line matching @3, or an error unless @4 is
# set; sets line (empty: neither, the app died or time ran out).
wait_log() {
  line=
  local lines
  for _ in $(seq "$2"); do
    lines=$(app_log "$1")
    line=$(grep -E "$3" <<<"$lines" | head -n 1 || true)
    [ -n "$line" ] && return
    if [ -z "${4-}" ]; then
      line=$(grep -E '^E/' <<<"$lines" | head -n 1 || true)
      [ -n "$line" ] && return
    fi
    sleep 1
  done
}

# The app alive SETTLE_S seconds on as pid @2, no crash since @1; its log printed.
check_alive() {
  sleep "$SETTLE_S"
  local now crashes
  now=$(app_pid)
  [[ -n $2 && $now = "$2" ]] ||
    problem "the app is not alive as pid ${2:-unknown} ${SETTLE_S} s later (now: ${now:-none})"
  crashes=$("$ADB" logcat -d -b crash -T "$1" | sed '/^-----/d' | grep -F "$PKG" || true)
  if [ -n "$crashes" ]; then
    printf '%s\n' "$crashes" | sed 's/^/  crash: /'
    problem "the app crashed"
  fi
  app_log "$1" | sed 's/^/  logcat: /'
}

# The provider asked for its roots from the shell; the answer printed. Sets provider to rows,
# refused (MANAGE_DOCUMENTS) or other.
ask_provider() {
  local answer
  answer=$("$ADB" shell content query --uri "content://$AUTHORITY/root" 2>&1 || true)
  printf '%s\n' "$answer" | head -n 12 | sed 's/^/  content: /'
  if grep -q '^Row: ' <<<"$answer"; then
    provider=rows
  elif grep -q "Error while accessing provider:$AUTHORITY" <<<"$answer"; then
    provider=refused
  else
    provider=other
  fi
}

# After a root opened: the provider asked, then by hand if the shell is refused. @1 names the root
# as the picker shows it.
check_provider() {
  ask_provider
  case $provider in
    refused)
      echo "usb-provider-smoke: the shell may not query the provider (MANAGE_DOCUMENTS):" \
        "root listing, walk, reads against $EXPECT and mode \"w\" not checked from the shell"
      if [ "$TTY" -eq 1 ]; then
        if confirm "open the system file picker (Files app, menu: the roots). Is \"$1\" listed," \
          "do its folders open, and does hello.txt open and show its text?"; then
          echo "usb-provider-smoke: ok: by hand in the picker: \"$1\" listed, folders and hello.txt open"
        else
          problem "by hand in the picker: \"$1\" not as expected (owner)"
        fi
      else
        unchecked=1
      fi ;;
    rows)
      problem "the shell reached the provider, unlike on 2026-12-20: the walk through content" \
        "is not written; see docs/probes/provider.md" ;;
    *) problem "the provider's answer is neither rows nor the refusal" ;;
  esac
}

phase_image() {
  echo "usb-provider-smoke: == phase image =="
  "$ADB" shell am force-stop "$PKG"
  PUSHED=1
  "$ADB" shell -T "run-as $PKG sh -c 'mkdir -p files && cat > files/smoke.img'" < "$IMAGE"
  local want have
  want=$(sha256sum < "$IMAGE" | cut -d' ' -f1)
  have=$(as_app sha256sum files/smoke.img | cut -d' ' -f1)
  [ "$have" = "$want" ] || { problem "smoke.img pushed as $have, not $want"; return; }
  echo "usb-provider-smoke: smoke.img pushed, sha256 $have"
  local since pid
  since=$(device_now)
  "$ADB" shell am start -W -n "$PKG/.DebugImageActivity" --es image smoke.img | sed 's/^/  am: /'
  wait_log "$since" "$IMAGE_TIMEOUT_S" '^I/abfs.*image:smoke\.img: opened, root '
  pid=$(app_pid)
  check_alive "$since" "$pid"
  case $line in
    I/*) echo "usb-provider-smoke: ok: ${line#*: }" ;;
    E/*) problem "the image did not open: ${line#*: }"; return ;;
    *) problem "no open logged within $IMAGE_TIMEOUT_S s"; return ;;
  esac
  check_provider "the smoke image's label, or $(sed -n 's/.*opened, root //p' <<<"$line" | tr -d '\r')"
}

# Set by phase_walk: the stick's root id, and since and pid of its app.
ROOT_ID=
phase_walk() {
  echo "usb-provider-smoke: == phase walk =="
  "$ADB" shell am force-stop "$PKG"
  if [ "$TTY" -eq 1 ]; then
    ask "plug the stick in (OTG adapter), if it is not. If Android offers to set up or format it," \
      "dismiss it, never accept (G30)."
  else
    say "no terminal: the stick is taken as plugged in already"
  fi
  local since pid
  since=$(device_now)
  "$ADB" shell am start -W -n "$PKG/.MainActivity" | sed 's/^/  am: /'
  say "tap \"Allow\" in the permission dialog for the USB device on the tablet"
  wait_log "$since" "$TIMEOUT_S" '^I/abfs.*usb:.*: opened, root '
  pid=$(app_pid)
  check_alive "$since" "$pid"
  case $line in
    I/*) echo "usb-provider-smoke: ok: ${line#*: }" ;;
    E/*) problem "the stick did not open: ${line#*: }"; return ;;
    *) problem "no open logged within $TIMEOUT_S s"; return ;;
  esac
  ROOT_ID=$(sed -n 's/.*opened, root //p' <<<"$line" | tr -d '\r')
  check_provider "abfs-usb-test"
}

phase_unplug() {
  echo "usb-provider-smoke: == phase unplug =="
  if [ -z "$ROOT_ID" ]; then
    say "the stick must be plugged in"
    phase_walk
    [ -n "$ROOT_ID" ] || return
  fi
  local pulled pid t0
  pid=$(app_pid)
  pulled=$(device_now)
  t0=$SECONDS
  say "UNPLUG THE STICK NOW"
  wait_log "$pulled" "$TIMEOUT_S" "^I/abfs.*root $ROOT_ID: closed" errors-too
  echo "usb-provider-smoke: $((SECONDS - t0)) s from the prompt to: ${line:-nothing}"
  check_alive "$pulled" "$pid"
  case $line in
    I/*) echo "usb-provider-smoke: ok: root $ROOT_ID closed" ;;
    *) problem "no close of root $ROOT_ID logged within $TIMEOUT_S s of the prompt" ;;
  esac
  echo "usb-provider-smoke: errors of the pull (EPROTO, ENODEV expected if a read was in flight):"
  app_log "$pulled" | grep -E 'EPROTO|ENODEV|error|gone' | sed 's/^/  pull: /' || true
  ask_provider
  if [ "$TTY" -eq 1 ] && [ "$provider" = refused ]; then
    if confirm "in the system file picker, is \"abfs-usb-test\" gone from the roots?"; then
      echo "usb-provider-smoke: ok: by hand in the picker: the root is gone"
    else
      problem "by hand in the picker: the root is still listed (owner)"
    fi
  elif [ "$provider" = refused ]; then
    unchecked=1
  fi
}

case $PHASE in
  image) phase_image ;;
  walk) phase_walk ;;
  unplug) phase_unplug ;;
  both)
    phase_walk
    [ "$fail" -ne 0 ] || phase_unplug ;;
esac

if [ "$fail" -ne 0 ]; then
  echo "usb-provider-smoke: FAILED (log $LOG)"
  exit 1
fi
if [ "$unchecked" -ne 0 ]; then
  echo "usb-provider-smoke: INCOMPLETE: the provider was not checked: the shell is refused" \
    "(MANAGE_DOCUMENTS) and nobody checked by hand (log $LOG)"
  exit 3
fi
echo "usb-provider-smoke: passed (log $LOG)"
