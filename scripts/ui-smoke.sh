#!/bin/bash
# SPDX-License-Identifier: GPL-2.0-only
# UI smoke test (plan-goal6 S7): the app's own screens on the owner's tablet, with the smoke image as
# the debug build's image root (decision E11), so without a stick. The debug build logs what is on its
# screen and where each control is (tools/app/rust/src/view/watch.rs); this script taps there. It
# checks, in this order:
#   a  the app draws, and the state it shows is the image's
#   b  the gear, Back, a second Back that leaves the app, and starting it again
#   c  dark and light, the size of text, rotation
#   e  a slow tap and one that moves a little press; a drag scrolls and presses nothing
#   f  "Open in the file browser" brings the Files app, Back comes back
#   g  "Share the report" brings Android's share sheet, which is closed: nothing is shared
#   h  the option "Open unverified files too" outlives the app, on and off
#   i  a file that cannot be verified: refused, the warning, "Open such files anyway"
#   j  30 s at rest, k the times of the frames: numbers, not judged
#   d  the screen off and on again: last, as the owner may have to unlock the tablet
# Each ends with a line "ok" or "FAILED"; then a summary. Exit 0: all passed; 1: not.
# On the tablet it touches the app and the files it pushed, nothing else: every tap, key and picture
# is made only with the app in front, or a Back with the Files app or the share sheet there. It does
# not start with a USB disk attached or the screen locked (it asks and waits UNLOCK_S). It changes
# settings of the tablet (night mode, size of text, rotation, the screen's time limit, notifications
# that pop up over an app) and puts them back at the end, also if it is stopped or fails. What they
# were is in $ABFS/logs/ui-smoke.before.* until then: a run that was killed is made good by the next.
# Pictures, for whoever checks the run, in $ABFS/logs/ui-smoke-pictures: only the part of the screen
# that the app draws on, without the system's bars. None of the Files app or the share sheet, which
# can show what is the owner's.
# Installs the debug APK that scripts/android-build.sh made (this script builds nothing); an installed
# copy of the app is removed first, its settings with it. At the end, also after a failure, the app is
# uninstalled, unless --keep. --no-install: the installed app is used and kept, and what the script
# pushed is removed; but it may show notifications from then on.
# Log: $ABFS/logs/ui-smoke.log (ABFS defaults to /var/tmp/abfs), or $LOG. adb and the device: as
# scripts/usb-provider-smoke.sh.
# usage: scripts/ui-smoke.sh [--serial ID] [--keep] [--no-install]
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
# shellcheck source=scripts/lib.sh
. "$ROOT/scripts/lib.sh"

LOG=${LOG:-$ABFS/logs/ui-smoke.log}
OUT=${LOG%.log}-pictures
PKG=org.androidbcachefs
ACTIVITY=$PKG/.MainActivity
TAG=abfs
IMAGE=$ABFS/images/smoke/smoke.img
# What is pushed, and what the app writes beside it: DebugImageActivity and ProviderCheck.
APP_FILES=(files/smoke.img files/damaged.img files/report.txt files/report.txt.new
  files/selfcheck.manifest files/selfcheck.result)
# How long one adb call may take, one that moves a file, and how long a dropped adb is waited for.
ADB_CALL_S=20
ADB_FILE_S=300
RETRY_S=60
OPEN_S=120
# For a screen, or another app, to appear.
WAIT_S=15
UNLOCK_S=300
REST_S=30
SCREEN_TIMEOUT_MS=600000
SERIAL=${ANDROID_SERIAL-}
KEEP=0
INSTALL=1

usage() { echo "usage: scripts/ui-smoke.sh [--serial ID] [--keep] [--no-install]" >&2; exit 2; }
while [[ $# -gt 0 ]]; do
  case $1 in
    --serial) [[ $# -ge 2 ]] || usage; SERIAL=$2; shift 2 ;;
    --keep) KEEP=1; shift ;;
    --no-install) INSTALL=0; shift ;;
    *) usage ;;
  esac
done
[[ -f "$IMAGE" ]] || { echo "ui-smoke: no $IMAGE: run scripts/make-test-image.sh" >&2; exit 1; }

# The names of the controls, from the app's own texts.
declare -A T
for name in SETTINGS BACK SHARE OPEN_FILES UNVERIFIED_TOO OPEN_ANYWAY CANCEL ABOUT_REFUSED; do
  T[$name]=$(sed -n "s/^pub const $name: &str = \"\(.*\)\";\$/\1/p" "$ROOT/tools/ui/src/texts.rs")
  [[ -n "${T[$name]}" ]] || { echo "ui-smoke: no text $name in tools/ui/src/texts.rs" >&2; exit 1; }
done

if [[ -z "${ADB-}" ]] && ! command -v adb > /dev/null; then
  ADB=$HOME/.local/android/platform-tools/adb
  [[ -x "$ADB" ]] || { echo "ui-smoke: no adb on PATH and none at $ADB" >&2; exit 1; }
fi
need_adb
mkdir -p "$OUT"
# An earlier run's.
rm -f "${OUT:?}"/*.png
# -i: an interrupt must not take the log away from the clean-up.
exec > >(tee -i "$LOG") 2>&1
echo "ui-smoke: $(date -u +%FT%TZ), $(git -C "$ROOT" rev-parse --short HEAD)"

die() { echo "ui-smoke: FAILED: $*"; exit 1; }
say() { echo "ui-smoke: >>> OWNER: $*"; }

if [[ "$INSTALL" -eq 1 ]]; then
  [[ -f "$APP_APK_DEBUG" ]] || die "no $APP_APK_DEBUG: run scripts/android-build.sh"
  # -c, not -q: it reads all, or unzip would fail on the closed pipe.
  unzip -p "$APP_APK_DEBUG" lib/arm64-v8a/libabfs_app.so | grep -caF "ui-smoke: screen size=" > /dev/null ||
    die "$APP_APK_DEBUG does not log its screens: run scripts/android-build.sh again"
fi

if [[ -z "$SERIAL" ]]; then
  devices=$(timeout "$ADB_CALL_S" "$ADB" devices | sed '1d;/^$/d')
  if [[ "$(grep -c . <<<"$devices")" -ne 1 ]] || ! grep -q $'\tdevice$' <<<"$devices"; then
    printf '%s\n' "$devices"
    die "need exactly one authorized device on adb, or --serial; have the above"
  fi
  SERIAL=${devices%%$'\t'*}
fi
export ANDROID_SERIAL=$SERIAL

# @@ in the tablet's shell, for at most ADB_CALL_S; stdin is not the caller's.
device() { timeout "$ADB_CALL_S" "$ADB" shell "$@" < /dev/null; }
as_app() { device run-as "$PKG" "$@"; }
# @@ until it succeeds, for up to RETRY_S seconds: adb over Wi-Fi may drop for a while.
retry() {
  local end=$((SECONDS + RETRY_S))
  until "$@"; do
    [[ "$SECONDS" -lt "$end" ]] || return 1
    sleep 1
  done
}

device true || die "device $SERIAL is not reachable"
echo "ui-smoke: device $SERIAL: $(device getprop ro.product.model)," \
  "Android $(device getprop ro.build.version.release) (API $(device getprop ro.build.version.sdk))"
[[ "$(device getprop ro.kernel.qemu)" != 1 ]] || die "an emulator: the tablet only"

# --- Before anything is changed: no USB disk, and the screen on and unlocked.

usb=$(device dumpsys usb) || die "adb does not answer"
hosts=$(sed -n '/host_manager={/,/[a-z]_manager={/p' <<<"$usb")
if [[ -z "$hosts" ]]; then
  echo "ui-smoke: note: Android did not say which USB devices are attached"
elif grep -qE '(^|[^a-z_])class=8([^0-9]|$)' <<<"$hosts"; then
  die "a USB disk is attached: unplug it, this test is without a stick"
fi

is_unlocked() {
  local power policy
  power=$(device dumpsys power) || return 1
  policy=$(device dumpsys window policy) || return 1
  grep -q 'mWakefulness=Awake' <<<"$power" && ! grep -qE '^ *showing=true' <<<"$policy"
}
# The screen on and unlocked, by the owner if need be; fails after UNLOCK_S.
wait_unlocked() {
  local end=$((SECONDS + UNLOCK_S)) asked=0
  device input keyevent KEYCODE_WAKEUP || true
  sleep 1
  until is_unlocked; do
    if [[ "$asked" -eq 0 ]]; then
      asked=1
      # Without a PIN or the like this alone unlocks it; else it brings the question for it.
      device wm dismiss-keyguard || true
      sleep 2
      if is_unlocked; then return 0; fi
      say "please unlock the tablet (within $UNLOCK_S s)"
    fi
    [[ "$SECONDS" -lt "$end" ]] || return 1
    sleep 2
  done
}
wait_unlocked || die "the screen is off or locked"

# --- The tablet's settings: "SPACE KEY VALUE" lines in KEPT, as they were.

KEPT=$ABFS/logs/ui-smoke.before.${SERIAL//[^A-Za-z0-9]/_}

fail=0
problem() { echo "ui-smoke: FAILED: $*"; fail=1; }

# The setting @2 of @1 (system, global, or uimode) as Android has it now.
setting() {
  local value
  if [[ "$1" = uimode ]]; then
    value=$(device cmd uimode night) || return 1
    sed -n 's/^Night mode: *//p' <<<"$value"
  else
    device settings get "$1" "$2"
  fi
}
# @2 of @1 set to @3; "null" is a setting that nobody made.
set_setting() {
  if [[ "$1" = uimode ]]; then
    device cmd uimode night "$3" > /dev/null || return 1
  elif [[ "$3" = null ]]; then
    device settings delete "$1" "$2" > /dev/null || return 1
  else
    device settings put "$1" "$2" "$3" || return 1
  fi
  [[ "$(setting "$1" "$2")" = "$3" ]]
}
# As set_setting, what it was kept first.
change() {
  local was
  if ! grep -q "^$1 $2 " "$KEPT" 2> /dev/null; then
    was=$(setting "$1" "$2") || was=
    [[ "$was" =~ ^[A-Za-z0-9._-]+$ ]] || { problem "the setting $1 $2 cannot be read: not changed"; return 1; }
    echo "$1 $2 $was" >> "$KEPT" || return 1
  fi
  set_setting "$1" "$2" "$3" || { problem "the setting $1 $2 could not be made $3"; return 1; }
}
# @2 of @1 as it was before the script changed it.
put_back() {
  local was
  was=$(sed -n "s/^$1 $2 //p" "$KEPT")
  set_setting "$1" "$2" "$was" || { problem "the setting $1 $2 could not be made $was again"; return 1; }
}
# All of them put back, and KEPT removed; fails if one could not be.
put_all_back() {
  local space key was left=0
  [[ -f "$KEPT" ]] || return 0
  while read -r space key was; do
    retry set_setting "$space" "$key" "$was" ||
      { echo "ui-smoke: FAILED: the tablet's setting $space $key must be made $was again by hand"; left=1; }
  done < "$KEPT"
  [[ "$left" -eq 0 ]] || return 1
  rm -f "$KEPT"
  echo "ui-smoke: the tablet's settings are as they were"
}

TOUCHED=0
cleanup() {
  local status=$?
  set +e
  trap '' INT TERM HUP PIPE
  put_all_back || status=1
  if [[ "$TOUCHED" -eq 1 ]]; then
    device am force-stop "$PKG"
    if [[ "$INSTALL" -eq 0 ]] || [[ "$KEEP" -eq 1 ]]; then
      if retry as_app rm -f "${APP_FILES[@]}"; then
        echo "ui-smoke: $PKG left installed, the files of this run removed"
      else
        echo "ui-smoke: FAILED: could not remove the files of this run from $PKG"
        status=1
      fi
    elif timeout "$ADB_FILE_S" "$ADB" uninstall "$PKG" > /dev/null; then
      echo "ui-smoke: $PKG uninstalled, with its files"
    else
      echo "ui-smoke: FAILED: could not uninstall $PKG; remove it with: adb uninstall $PKG"
      status=1
    fi
  fi
  exit "$status"
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM HUP

if [[ -f "$KEPT" ]]; then
  echo "ui-smoke: an earlier run was cut off: its changes of the tablet's settings are taken back first"
  put_all_back || die "see above"
fi

# --- What the app logs.

# The newest state of the app's screen: watch.rs has its form.
SCREEN=
PID=
# Where find_control found one.
X=
Y=

device_now() { device "date '+%m-%d %H:%M:%S.000'"; }
app_pid() { device "pidof $PKG; true"; }
# The lines under the app's tag since @1 (device time), also those of an earlier process.
app_log() { device logcat -d -v brief -T "'$1'" -s "$TAG" | sed '/^-----/d'; }
# Those of the running process.
process_log() { device logcat -d -v brief --pid="$PID" -s "$TAG" | sed '/^-----/d'; }

# Wait up to @2 seconds from @1 (device time) for a line matching @3: sets line, empty if none came.
wait_log() {
  local lines end=$((SECONDS + $2))
  while true; do
    lines=$(app_log "$1") || lines=
    line=$(grep -E "$3" <<<"$lines" | head -n 1 || true)
    if [[ -n "$line" ]] || [[ "$SECONDS" -ge "$end" ]]; then return 0; fi
    sleep 1
  done
}

read_screen() {
  local lines
  [[ -n "$PID" ]] || return 1
  lines=$(process_log) || return 1
  SCREEN=$(sed -n 's/^[^:]*: ui-smoke: \(screen .*\)$/\1/p' <<<"$lines" | tail -n 1)
  [[ -n "$SCREEN" ]]
}
# How many frames the running process has drawn, as far as it said.
frames() {
  local lines count
  lines=$(process_log) || return 1
  count=$(sed -n 's/^[^:]*: ui-smoke: frames=\([0-9]*\) .*/\1/p' <<<"$lines" | tail -n 1)
  echo "${count:-0}"
}

# The word @1=... of SCREEN.
field() { sed -n "s/.* $1=\([^ ]*\).*/\1/p" <<<"${SCREEN%% | *}"; }
is() { [[ "$(field "$1")" = "$2" ]]; }
# Where the control named @1 is and what else is said of it: "LEFT,TOP,RIGHT,BOTTOM [on|off] [disabled]".
control() {
  awk -F ' [|] ' -v start="$1 @" '{
    for (i = 2; i <= NF; i++) if (index($i, start) == 1) { print substr($i, length(start) + 1); exit }
  }' <<<"$SCREEN"
}
has() { [[ -n "$(control "$1")" ]]; }
can_press() { has "$1" && [[ "$(control "$1")" != *disabled ]]; }
on_first() { has "${T[SETTINGS]}" && ! has "${T[BACK]}"; }
on_settings() { has "${T[BACK]}" && has "${T[SHARE]}"; }

# Wait for a screen of which @2... is true; if none comes, that @1 is not so is a problem.
wait_screen() {
  local what=$1 end=$((SECONDS + WAIT_S))
  shift
  while true; do
    if read_screen && "$@"; then return 0; fi
    [[ "$SECONDS" -lt "$end" ]] || break
    sleep 0.3
  done
  problem "not within $WAIT_S s: $what; the app last logged: ${SCREEN:-nothing}"
  return 1
}
# SCREEN once it stays the same.
settle() {
  local before='' end=$((SECONDS + WAIT_S))
  while [[ "$SECONDS" -lt "$end" ]]; do
    if read_screen && [[ "$SCREEN" = "$before" ]]; then return 0; fi
    before=$SCREEN
    sleep 0.4
  done
  problem "the screen does not come to rest"
  return 1
}
# Whether more than @1 frames were drawn, waited for.
wait_frames() {
  local now end=$((SECONDS + WAIT_S))
  while [[ "$SECONDS" -lt "$end" ]]; do
    now=$(frames) || now=0
    [[ "$now" -le "$1" ]] || return 0
    sleep 0.5
  done
  return 1
}

# --- What is in front, and the hand.

# The activity the user has in front, PACKAGE/CLASS; empty if none, as on a locked screen.
front() {
  local all
  all=$(device dumpsys activity activities) || return 1
  sed -nE '/(topResumedActivity=|ResumedActivity: )/{s/.* ([^ ]+\/[^ ]+) .*/\1/p;q}' <<<"$all"
}
# Wait until what is in front matches the pattern @1.
wait_front() {
  local end=$((SECONDS + WAIT_S))
  while true; do
    # shellcheck disable=SC2053 # a pattern
    if [[ "$(front || true)" = $1 ]]; then return 0; fi
    [[ "$SECONDS" -lt "$end" ]] || return 1
    sleep 0.5
  done
}
# Nothing is touched unless this passes: another app is the owner's.
in_front() {
  local now
  now=$(front) || now="unknown, adb does not answer"
  if [[ "$now" = "$ACTIVITY" ]]; then return 0; fi
  problem "the app is not in front (${now:-nothing is: is the screen locked?}); nothing more is touched here"
  return 1
}
back() { in_front && device input keyevent KEYCODE_BACK; }

# The control @1 on the part of the screen it can be seen on, scrolled to if need be: sets X and Y, its middle.
find_control() {
  local at left top right bottom a_left a_top a_right a_bottom bar try step
  for try in {1..15}; do
    settle || return 1
    at=$(control "$1")
    [[ -n "$at" ]] || { problem "no \"$1\" on the screen: $SCREEN"; return 1; }
    IFS=, read -r left top right bottom <<<"${at%% *}"
    IFS=, read -r a_left a_top a_right a_bottom <<<"$(field area)"
    X=$(((left + right) / 2))
    Y=$(((top + bottom) / 2))
    # Below the bar, in which the gear or the arrow back is.
    for bar in "${T[SETTINGS]}" "${T[BACK]}"; do
      if [[ "$bar" != "$1" ]] && has "$bar"; then
        bar=$(control "$bar")
        IFS=, read -r _ _ _ a_top <<<"${bar%% *}"
      fi
    done
    if [[ "$top" -ge "$a_top" ]] && [[ "$bottom" -le "$a_bottom" ]]; then return 0; fi
    in_front || return 1
    step=$(((a_bottom - a_top) / 6))
    [[ "$bottom" -gt "$a_bottom" ]] || step=$((-step))
    device input swipe $(((a_left + a_right) / 2)) $(((a_top + a_bottom) / 2 + step)) \
      $(((a_left + a_right) / 2)) $(((a_top + a_bottom) / 2 - step)) 500 || return 1
  done
  problem "\"$1\" could not be scrolled to in $try tries"
  return 1
}
# The control @1 pressed; the finger moves by @2 pixels (0) to the side in @3 milliseconds (a short tap).
press() {
  find_control "$1" || return 1
  in_front || return 1
  if [[ $# -eq 1 ]]; then
    device input tap "$X" "$Y"
  else
    device input swipe "$X" "$Y" $((X + $2)) "$Y" "$3"
  fi
}

# The part of the screen the app draws on, as OUT/@1.png. Only with the app in front, before and after.
picture() {
  in_front && settle || return 1
  if ! timeout "$ADB_CALL_S" "$ADB" exec-out screencap < /dev/null | python3 -I -c '
import struct, sys, zlib
raw = sys.stdin.buffer.read()
left, top, right, bottom = map(int, sys.argv[1].split(","))
width, height, form = struct.unpack_from("<3I", raw)
head = len(raw) - width * height * 4
# RGBA, 8 bits each, after 3 or 4 numbers.
if form != 1 or head not in (12, 16) or not (0 <= left < right <= width and 0 <= top < bottom <= height):
    sys.exit(f"screencap: {width}x{height}, format {form}, {len(raw)} bytes: not as expected")
rows = (raw[head + (y * width + left) * 4 : head + (y * width + right) * 4] for y in range(top, bottom))
def part(kind, data):
    return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))
size = struct.pack(">2I5B", right - left, bottom - top, 8, 6, 0, 0, 0)
with open(sys.argv[2], "wb") as png:
    png.write(b"\x89PNG\r\n\x1a\n" + part(b"IHDR", size))
    png.write(part(b"IDAT", zlib.compress(b"".join(b"\0" + row for row in rows))) + part(b"IEND", b""))
' "$(field area)" "$OUT/$1.png"; then
    rm -f "${OUT:?}/$1.png"
    problem "no picture $1"
    return 1
  fi
  in_front || { rm -f "${OUT:?}/$1.png"; return 1; }
  echo "ui-smoke: picture: $OUT/$1.png"
}

# --- The app.

# The app started, or brought back, as by its icon, and a new frame of it: sets PID.
start_app() {
  local before=0 was=$PID out
  if [[ -n "$PID" ]]; then before=$(frames) || before=0; fi
  out=$(device am start -W -a android.intent.action.MAIN -c android.intent.category.LAUNCHER -n "$ACTIVITY") ||
    { problem "the app could not be started"; return 1; }
  grep -E '^(Status|LaunchState|TotalTime):' <<<"$out" | sed 's/^/  am: /' || true
  PID=$(app_pid) || PID=
  [[ -n "$PID" ]] || { problem "the app has no process after its start"; return 1; }
  [[ "$PID" = "$was" ]] || before=0
  # Android did not start anything: the app had only been covered or was on its way out, not stopped, and what it
  # drew before is still there.
  if [[ "$before" -gt 0 ]] && grep -E '^LaunchState: UNKNOWN' <<<"$out" > /dev/null; then
    in_front
    return
  fi
  wait_frames "$before" || { problem "no frame within $WAIT_S s of the start"; return 1; }
  in_front
}
stop_app() {
  device am force-stop "$PKG" || { problem "the app could not be stopped"; return 1; }
  PID=
  SCREEN=
}
# The app in front, on its first screen.
to_first() {
  if [[ -z "$PID" ]] || [[ "$(front || true)" != "$ACTIVITY" ]]; then start_app || return 1; fi
  settle || return 1
  if on_first; then return 0; fi
  back && wait_screen "Back to the first screen" on_first
}
to_settings() {
  to_first && press "${T[SETTINGS]}" && wait_screen "the settings" on_settings
}

# The file @1 pushed into the app's own directory as @2.
push_image() {
  local want have
  timeout "$ADB_FILE_S" "$ADB" shell -T "run-as $PKG sh -c 'mkdir -p files && cat > files/$2'" < "$1" || true
  want=$(sha256sum < "$1" | cut -d' ' -f1)
  have=$(as_app sha256sum "files/$2" | cut -d' ' -f1) || have=nothing
  [[ "$have" = "$want" ]] || { problem "$2 pushed as $have, not $want"; return 1; }
}
# The pushed image @1 opened as a root: the one with the UUID.
open_image() {
  local since
  since=$(device_now) || return 1
  device am start -W -n "$PKG/.DebugImageActivity" --es image "$1" > /dev/null || true
  wait_log "$since" "$OPEN_S" "image:${1//./\\.}: opened, root |^E/"
  [[ "$line" = *": opened, root $UUID" ]] || { problem "$1 did not open: ${line:-nothing logged}"; return 1; }
}
# The self-check of the image's root (ProviderCheck.java), which reads every file through the provider: sets line.
self_check() {
  local since
  since=$(device_now) || return 1
  device am start -W --activity-multiple-task -n "$PKG/.DebugImageActivity" --es check "$UUID" > /dev/null || true
  wait_log "$since" "$OPEN_S" "selfcheck $UUID: (done|failed): "
  line=${line#*: }
}
# The option "Open unverified files too" made @1, from the settings.
set_option() {
  if is unverified "$1"; then return 0; fi
  press "${T[UNVERIFIED_TOO]}" && wait_screen "the option is $1" is unverified "$1"
}

# --- The checks. Each says what is wrong itself, by problem, and then returns at once.

check_a() {
  push_image "$IMAGE" smoke.img && open_image smoke.img && start_app || return 1
  wait_screen "the image is open, with no damage recorded" is disks "$UUID:open:NoDamageRecorded" || return 1
  if ! { on_first && has "${T[OPEN_FILES]}" && is failed 0 && is stopped 0 && is opening 0; }; then
    problem "not the first screen with one open disk: $SCREEN"
    return 1
  fi
  picture a-first
}

check_b() {
  local pid=$PID end
  to_settings && picture b-settings && back && wait_screen "Back from the settings" on_first && back || return 1
  end=$((SECONDS + WAIT_S))
  while [[ "$(front || true)" = "$ACTIVITY" ]]; do
    [[ "$SECONDS" -lt "$end" ]] || { problem "a second Back does not leave the app"; return 1; }
    sleep 0.5
  done
  # Until Android has stopped it: only then a new start has to draw anew.
  sleep 3
  start_app && wait_screen "the first screen after a new start" on_first || return 1
  [[ "$PID" = "$pid" ]] || { problem "Back ended the app: pid $pid, now $PID"; return 1; }
  is disks "$UUID:open:NoDamageRecorded" || { problem "the disk is no longer open: $SCREEN"; return 1; }
}

is_wide() { local size; size=$(field size); [[ "${size%x*}" -gt "${size#*x}" ]]; }
is_tall() { ! is_wide; }

check_c() {
  local night turned=is_wide
  local -A mode=([0]=no [1]=yes)
  to_first || return 1
  night=$(field night)
  for night in $((1 - night)) "$night"; do
    change uimode night "${mode[$night]}" && wait_screen "night=$night" is night "$night" || return 1
    is dark "$night" ||
      { problem "drawn dark: $(field dark), Android says $night (is \"Appearance\" as the system?)"; return 1; }
    picture "c-night-$night" || return 1
  done
  put_back uimode night || return 1
  change system font_scale 1.5 && wait_screen "text of 1.5 times the size" is text 1.50 && picture c-large-text &&
    put_back system font_scale || return 1
  change system accelerometer_rotation 0 && change system user_rotation 0 && sleep 2 && settle || return 1
  if is_wide; then turned=is_tall; fi
  change system user_rotation 1 && wait_screen "turned by a quarter" "$turned" && picture c-turned || return 1
  put_back system user_rotation && put_back system accelerometer_rotation && settle
}

check_e() {
  local density few option before after y
  to_first || return 1
  density=$(field density)
  # 4 points: a finger may move by 8 (tools/ui/src/look.rs).
  few=$(awk -v density="$density" 'BEGIN { print int(4 * density) }')
  press "${T[SETTINGS]}" 0 1000 && wait_screen "a tap of 1 s presses" on_settings || return 1
  back && wait_screen "Back from the settings" on_first || return 1
  press "${T[SETTINGS]}" "$few" 150 && wait_screen "a tap that moves by $few pixels presses" on_settings || return 1
  # Wide and with large text, so that there is something to scroll.
  change system font_scale 2.0 && wait_screen "text of twice the size" is text 2.00 || return 1
  change system accelerometer_rotation 0 && change system user_rotation 0 && sleep 2 && settle || return 1
  if is_tall; then
    change system user_rotation 1 && wait_screen "a wide screen" is_wide || return 1
  fi
  # From the middle of the checkbox up.
  find_control "${T[UNVERIFIED_TOO]}" || return 1
  option=$(field unverified)
  before=$(control "${T[UNVERIFIED_TOO]}")
  IFS=, read -r _ y _ <<<"$(field area)"
  y=$((y + 2))
  in_front && device input swipe "$X" "$Y" "$X" "$y" 800 && sleep 1 && settle || return 1
  after=$(control "${T[UNVERIFIED_TOO]}")
  if ! { on_settings && is unverified "$option" && [[ "${after#* }" = "${before#* }" ]]; }; then
    problem "a drag pressed something: $SCREEN"
    return 1
  fi
  IFS=, read -r _ before _ <<<"$before"
  IFS=, read -r _ after _ <<<"$after"
  [[ "$after" -lt $((before - (Y - y) / 2)) ]] ||
    { problem "a drag of $((Y - y)) pixels scrolled from $before to $after"; return 1; }
  echo "ui-smoke: a drag of $((Y - y)) pixels scrolled by $((before - after))"
  put_back system font_scale && put_back system user_rotation && put_back system accelerometer_rotation
}

check_f() {
  local activities seen backs=0
  to_first && press "${T[OPEN_FILES]}" || return 1
  wait_front '*documentsui*' ||
    { problem "the Files app did not come; in front: $(front || true)"; return 1; }
  sleep 2
  activities=$(device dumpsys activity activities) || activities=
  if grep -F "dat=content://$PKG.documents" <<<"$activities" | grep -F android.intent.action.VIEW > /dev/null; then
    echo "ui-smoke: the Files app was asked for an address of our provider"
  else
    echo "ui-smoke: note: Android does not say which address the Files app was asked for"
  fi
  # The names on its screen are looked at for one of ours, never printed: it can show the owner's.
  seen=$(timeout "$ADB_CALL_S" "$ADB" exec-out uiautomator dump /dev/tty < /dev/null 2> /dev/null |
    grep -c 'text="hello.txt"' || true)
  if [[ "$seen" -gt 0 ]]; then
    echo "ui-smoke: the Files app shows hello.txt, a file of the image"
  else
    echo "ui-smoke: note: hello.txt was not found on the Files app's screen: whether it is at our disk is not known"
  fi
  while [[ "$backs" -lt 4 ]] && [[ "$(front || true)" = *documentsui* ]]; do
    device input keyevent KEYCODE_BACK || return 1
    backs=$((backs + 1))
    sleep 2
  done
  wait_front "$ACTIVITY" ||
    { problem "$backs times Back do not come back from the Files app; in front: $(front || true)"; return 1; }
  echo "ui-smoke: back from the Files app after $backs times Back"
  wait_screen "the first screen after the Files app" on_first
}

# Android's share sheet, by the names of its activities.
SHEET='*@(hooser|esolver)*'
check_g() {
  to_settings && press "${T[SHARE]}" || return 1
  wait_front "$SHEET" || { problem "the share sheet did not come; in front: $(front || true)"; return 1; }
  sleep 1
  # shellcheck disable=SC2053 # a pattern
  [[ "$(front || true)" = $SHEET ]] || { problem "the share sheet went away by itself"; return 1; }
  device input keyevent KEYCODE_BACK || return 1
  wait_front "$ACTIVITY" || { problem "Back does not close the share sheet; in front: $(front || true)"; return 1; }
  wait_screen "the settings after the share sheet" on_settings
}

check_h() {
  to_settings && set_option off && set_option on && picture h-on || return 1
  # Time to be written; "off" gets none.
  sleep 2
  stop_app && to_settings || return 1
  is unverified on || { problem "the option was on, and is off after a new start"; return 1; }
  picture h-on-again && set_option off && stop_app && to_settings || return 1
  is unverified off || { problem "the option was switched off, and is on after a new start"; return 1; }
  picture h-off
}

# The smoke image with one bit changed in the checksum of each node of its extents, as @1: what leads to the
# data of every file cannot be verified then, and nothing else is wrong. The places: fs/format.rs of the engine.
damaged_image() {
  python3 -I - "$IMAGE" "$1" <<'PY'
import struct, sys
image = bytearray(open(sys.argv[1], "rb").read())
SB, SECTOR, BSET_MAGIC, EXTENTS = 4096, 512, 0x90135C78B99E07F5, 0
magic = struct.unpack_from("<Q", image, SB + 40)[0] ^ BSET_MAGIC
block = struct.unpack_from("<H", image, SB + 120)[0] * SECTOR
changed = 0
# A node: its checksum (16 bytes), the magic, then flags with the btree's number in bits 0-3 and 9-24.
for at in range(0, len(image) - 32, block):
    found, flags = struct.unpack_from("<2Q", image, at + 16)
    if found == magic and (flags & 15 | (flags >> 9 & 0xFFFF) << 4) == EXTENTS:
        image[at] ^= 1
        changed += 1
        print(f"ui-smoke: damaged.img: bit 0 of byte {at} changed")
open(sys.argv[2], "wb").write(image)
sys.exit(0 if changed else "no node of the extents found")
PY
}

check_i() {
  local since x y lines
  damaged_image "$OUT/damaged.img" || { problem "no damaged image"; return 1; }
  stop_app && push_image "$OUT/damaged.img" damaged.img || return 1
  rm -f "${OUT:?}/damaged.img"
  open_image damaged.img || return 1
  since=$(device_now) && self_check || return 1
  lines=$(app_log "$since") || lines=
  if [[ "$line" != "selfcheck $UUID: failed: "* ]] || ! grep -q '^E/.*: Unverified: ' <<<"$lines"; then
    problem "the provider did not refuse a file as unverified: ${line:-nothing logged}"
    return 1
  fi
  echo "ui-smoke: refused: $line"
  start_app && wait_screen "the warning" can_press "${T[OPEN_ANYWAY]}" && picture i-warning || return 1
  # Closed, then opened again by its button, with a tap at once where "Open such files anyway" will be.
  find_control "${T[OPEN_ANYWAY]}" || return 1
  x=$X
  y=$Y
  press "${T[CANCEL]}" && wait_screen "the button to the closed warning" has "${T[ABOUT_REFUSED]}" &&
    picture i-closed && find_control "${T[ABOUT_REFUSED]}" || return 1
  # Lines of the second in which device_now is asked count too.
  sleep 1.1
  since=$(device_now) && in_front || return 1
  device "input tap $X $Y; sleep 0.2; log -t $TAG 'ui-smoke: early'; input tap $x $y; log -t $TAG 'ui-smoke: tapped'" ||
    return 1
  sleep 2
  wait_screen "the warning stays after a tap in its first second" can_press "${T[OPEN_ANYWAY]}" || return 1
  is unverified off || { problem "a tap in the warning's first second allowed such files"; return 1; }
  lines=$(app_log "$since") || lines=
  # The tap proves something only if the button was there and disabled, before it and after it.
  awk -v name="${T[OPEN_ANYWAY]} @" '
    /ui-smoke: early$/ { early = shown }
    /ui-smoke: tapped$/ { tapped = early && !open }
    /ui-smoke: screen / && index($0, name) {
      rest = substr($0, index($0, name)); sub(/ [|] .*/, "", rest)
      if (rest ~ / disabled$/) shown = 1; else open = 1
    }
    END { exit !tapped }' <<<"$lines" ||
    { problem "the tap did not fall into the warning's first second: nothing is proved about it"; return 1; }
  press "${T[OPEN_ANYWAY]}" && wait_screen "such files are allowed" is unverified on || return 1
  self_check || return 1
  [[ "$line" = "selfcheck $UUID: done: ok"* ]] ||
    { problem "with the option on not every file was read: ${line:-nothing logged}"; return 1; }
  echo "ui-smoke: with the option: $line"
  to_first && picture i-after && to_settings && set_option off
}

# The processor time of the app so far, in ticks: user and system, from /proc/PID/stat.
ticks() {
  local stat
  stat=$(as_app cat "/proc/$PID/stat") || return 1
  # After the name, which is in brackets.
  awk '{ print $12 + $13 }' <<<"${stat##*) }"
}
check_j() {
  local frames_then frames_now ticks_then ticks_now hz
  to_first || return 1
  sleep 2
  hz=$(device getconf CLK_TCK) || hz=100
  if ! { frames_then=$(frames) && ticks_then=$(ticks); }; then problem "the app's numbers cannot be read"; return 1; fi
  sleep "$REST_S"
  if ! { frames_now=$(frames) && ticks_now=$(ticks); }; then problem "the app's numbers cannot be read"; return 1; fi
  echo "ui-smoke: at rest for $REST_S s: $((frames_now - frames_then)) frames," \
    "$(((ticks_now - ticks_then) * 1000 / hz)) ms of processor time"
}

# Of a debug build, which also looks for its controls in each frame; the time is that of the render thread
# until OpenGL has its orders, not until the picture is on the screen.
check_k() {
  local lines
  lines=$(app_log "$BEGAN") || { problem "the app's log cannot be read"; return 1; }
  sed -n 's/^[^:]*: ui-smoke: frames=\([0-9]*\) new=\([0-9]*\) ms=\([0-9.]*\) longest=\([0-9.]*\) at=\([0-9.]*\)$/\1 \2 \3 \4 \5/p' \
    <<<"$lines" | awk '
    $1 == 1 { printf "ui-smoke: a first frame: %s ms, done %s s after the first call about the screens\n", $3, $5; next }
    { count += $2; ms += $3; if ($4 > longest) longest = $4 }
    END {
      if (!count) exit 1
      printf "ui-smoke: %d later frames: %.1f ms each, the longest %.1f ms\n", count, ms / count, longest
    }' || { problem "no frames in the log"; return 1; }
}

check_d() {
  local before power end pid
  to_first || return 1
  pid=$PID
  device input keyevent KEYCODE_SLEEP || return 1
  end=$((SECONDS + WAIT_S))
  while true; do
    power=$(device dumpsys power) || power="mWakefulness=Awake"
    [[ "$power" = *mWakefulness=Awake* ]] || break
    [[ "$SECONDS" -lt "$end" ]] || { problem "the screen does not go off"; return 1; }
    sleep 0.5
  done
  sleep 3
  before=$(frames) || return 1
  wait_unlocked || { problem "the tablet was not unlocked within $UNLOCK_S s"; return 1; }
  wait_front "$ACTIVITY" || { problem "the app is not in front once the screen is on again"; return 1; }
  wait_frames "$before" || { problem "no frame without a touch once the screen is on again"; return 1; }
  wait_screen "the first screen after the screen was off" on_first || return 1
  [[ "$PID" = "$pid" ]] || { problem "another process: pid $pid, now $PID"; return 1; }
  picture d-on-again
}

# The settings that c and e change, as they were: a check that failed must not make the next one fail.
put_checks_back() {
  local space key
  while read -r space key; do
    if grep -q "^$space $key " "$KEPT" 2> /dev/null; then put_back "$space" "$key" || true; fi
  done <<<$'uimode night\nsystem font_scale\nsystem user_rotation\nsystem accelerometer_rotation'
}

SUMMARY=()
# The check @1, which is @2; and after it: the process is alive, drew well, and did not crash.
run_check() {
  local since now lines crashes all=$fail result=ok
  fail=0
  echo "ui-smoke: == $1: $2 =="
  since=$(device_now) || since=$BEGAN
  if ! "check_$1" && [[ "$fail" -eq 0 ]]; then problem "$1 ended early: a call of adb failed"; fi
  now=$(retry app_pid) || now=unknown
  if [[ -z "$PID" ]] || [[ "$now" != "$PID" ]]; then
    problem "the app is not alive as pid ${PID:-unknown} (now: ${now:-none})"
  fi
  if lines=$(app_log "$since"); then
    # view.rs and UiView.java say so when a frame fails or the plain text takes over.
    if grep -E 'OpenGL error|cannot be drawn|a frame of the screen' <<<"$lines"; then problem "drawing failed (above)"; fi
    grep -v ': ui-smoke: ' <<<"$lines" | sed 's/^/  logcat: /' || true
  else
    problem "the app's log cannot be read"
  fi
  if crashes=$(device logcat -d -b crash -T "'$since'"); then
    if grep -F "$PKG" <<<"$crashes"; then problem "the app crashed (above)"; fi
  else
    problem "the crash log cannot be read"
  fi
  if [[ "$fail" -ne 0 ]]; then
    result=FAILED
    put_checks_back
  fi
  echo "ui-smoke: $result: $1: $2"
  SUMMARY+=("$result: $1: $2")
  if [[ "$all" -ne 0 ]]; then fail=1; fi
}

# The image's UUID, at 56 in its superblock: the root's id.
UUID=$(od -An -tx1 -j $((4096 + 56)) -N 16 "$IMAGE" | tr -d ' \n' |
  sed -E 's/^(.{8})(.{4})(.{4})(.{4})(.{12})$/\1-\2-\3-\4-\5/')
BEGAN=$(device_now) || die "adb does not answer"

installed=$(device "pm path $PKG; true") || die "adb does not answer"
if [[ "$INSTALL" -eq 1 ]]; then
  if [[ "$installed" = package:* ]]; then
    echo "ui-smoke: $PKG was installed: removed first, with its settings"
    timeout "$ADB_FILE_S" "$ADB" uninstall "$PKG" > /dev/null || die "could not uninstall $PKG"
  fi
  TOUCHED=1
  timeout "$ADB_FILE_S" "$ADB" install -r "$APP_APK_DEBUG" > /dev/null || die "could not install $APP_APK_DEBUG"
else
  [[ "$installed" = package:* ]] || die "--no-install, but $PKG is not installed"
  TOUCHED=1
  device am force-stop "$PKG" || die "adb does not answer"
fi
# The question for notifications would lie over the app. Android below 13 has no such permission.
device pm grant "$PKG" android.permission.POST_NOTIFICATIONS > /dev/null 2>&1 || true
say "leave the tablet alone until this script ends: it taps by itself; near the end it may ask you to unlock it"
# The screen stays on, and nothing pops up under a tap or in a picture.
change system screen_off_timeout "$SCREEN_TIMEOUT_MS" || exit 1
change global heads_up_notifications_enabled 0 || exit 1

run_check a "the app draws, and shows the state of the image"
if [[ "$fail" -eq 0 ]]; then
  run_check b "the gear, Back, Back again, and a new start"
  run_check c "dark and light, large text, rotation"
  run_check e "slow and moving taps press, a drag scrolls"
  run_check f "\"${T[OPEN_FILES]}\" and back"
  run_check g "\"${T[SHARE]}\": the share sheet"
  run_check h "the option for unverified files is kept, and off when switched off"
  run_check i "a file that cannot be verified, and the warning"
  run_check j "at rest"
  run_check k "the times of the frames"
  run_check d "the screen off and on"
else
  echo "ui-smoke: the other checks are left out: they need what a checks"
fi

echo "ui-smoke: == summary =="
printf 'ui-smoke: %s\n' "${SUMMARY[@]}"
echo "ui-smoke: look at the pictures in $OUT: whether they look right is not checked here"
if [[ "$fail" -ne 0 ]]; then
  echo "ui-smoke: FAILED (log $LOG)"
  exit 1
fi
echo "ui-smoke: passed (log $LOG)"
