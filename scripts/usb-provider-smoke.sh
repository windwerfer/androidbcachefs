#!/bin/bash
# SPDX-License-Identifier: GPL-2.0-only
# Provider smoke test (plan-goal5 S9): the app's DocumentsProvider (tools/app, debug APK) on the
# owner's tablet, adb over Wi-Fi.
#   --phase image:  no owner (decision E11): smoke.img pushed into the app's files directory
#                   (run-as, as android-smoke.sh pushes it), DebugImageActivity started (DUMP:
#                   the shell has it), the image's root opened (the app's log), the app alive
#                   SETTLE_S seconds later and no crash, then the self-check; at the end the image
#                   removed. EXPECT defaults to the smoke image's manifest.
#   --phase walk:   owner present (AGENTS.md sections 1.2-1.3, E12): the owner plugs the stick and
#                   taps "Allow"; the stick's root opened (the app's log), the app alive, no crash,
#                   then the self-check, and with a terminal a look in the Files app by the owner.
#                   EXPECT defaults to the stick's manifest.
#   --phase unplug: owner present, the stick open (else the app is started to open it): the owner
#                   pulls the stick; its root must be closed (the app's log), the app alive and no
#                   crash, and the root no longer listed (the self-check); the errors of the pull
#                   printed (docs/probes/usb.md: EPROTO, ENODEV).
#   --phase both:   walk, then unplug (the default).
#   --phase replug: owner present: a file of the stick ($HELD) held open in the app over an unplug
#                   and a replug, in one app process (no force-stop, the same pid, else it fails).
#                   The old descriptor must fail with EIO after the unplug and again after the
#                   replug, each time because its handle's volume was closed (the app's log), the
#                   same document id then opens anew and reads as EXPECT says, and the old
#                   descriptor's release is seen to log no error (review-goal5 finding 1).
# The self-check: adb's shell may not query the provider (MANAGE_DOCUMENTS, docs/probes/provider.md),
# so DebugImageActivity --es check ROOT runs it inside the app's uid (owner decision 2026-12-20,
# option A; tools/app/src/debug ProviderCheck): the root listed, every document walked, every file
# read through its proxy descriptor and hashed, each write mode tried on one file, every document
# asked for through the root's tree URI and one outside a subdirectory's tree. The script pulls
# its manifest and result (run-as), compares the manifest with EXPECT as the provider shows the
# tree (a symlink as its target), and wants every write mode refused with
# UnsupportedOperationException, the root's flags FLAG_LOCAL_ONLY | FLAG_SUPPORTS_IS_CHILD (18)
# only, no document flag, every document allowed through the root's tree and the one outside a
# subdirectory's tree refused with SecurityException (isChildDocument, owner decision 2026-12-20).
# Exit 0: passed; 1: failed.
# Builds the APKs (scripts/android-build.sh), installs the debug one, and at the end, also after a
# failure, uninstalls it: the tablet is left as it was, unless --keep. --no-install: neither builds
# nor installs; the installed app is used and kept, and only what the script pushed is removed;
# but it may show notifications from then on.
# Log: $ABFS/logs/usb-provider-smoke.log (ABFS defaults to /var/tmp/abfs), or $LOG. adb: $ADB, the
# one on PATH, or $HOME/.local/android/platform-tools/adb; the device: --serial, $ANDROID_SERIAL, or
# the one authorized device `adb devices` lists (docs/android-build.md).
# usage: scripts/usb-provider-smoke.sh [--phase image|walk|unplug|both|replug] [--serial ID]
#                                      [--expect MANIFEST] [--keep] [--no-install]
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
# shellcheck source=scripts/android-env.sh
. "$ROOT/scripts/android-env.sh"

LOG=${LOG:-$ABFS/logs/usb-provider-smoke.log}
PKG=org.androidbcachefs
# The library's logcat tag (tools/app/rust/src/jni.rs).
TAG=abfs
# The self-check's files in the app's files directory (ProviderCheck.java), and its copies here.
CHECK_FILES=(files/selfcheck.manifest files/selfcheck.result)
OUT=${LOG%.log}
IMAGE=$ABFS/images/smoke/smoke.img
IMAGE_MANIFEST=$ABFS/images/smoke/smoke.manifest
STICK_MANIFEST=$ABFS/images/usb-stick/usb-stick.manifest
# The file --phase replug holds open (docs/usb-stick.md).
HELD=large-128m.bin
# The budget for an image's open.
IMAGE_TIMEOUT_S=120
# The budget for the stick's open (the owner's tap on "Allow"), for its close after the prompt and
# for each step of the replug check (ProviderCheck gives up earlier, with the reason).
TIMEOUT_S=600
# How long the app must stay alive after an open or a close.
SETTLE_S=10
# How long one adb call may take where adb may drop, and how long a dropped adb is waited for.
ADB_CALL_S=20
RETRY_S=60
PHASE=
SERIAL=${ANDROID_SERIAL-}
EXPECT=
KEEP=0
INSTALL=1

usage() {
  echo "usage: scripts/usb-provider-smoke.sh [--phase image|walk|unplug|both|replug] [--serial ID] [--expect MANIFEST] [--keep] [--no-install]" >&2
  exit 2
}
while [[ $# -gt 0 ]]; do
  case $1 in
    --phase) [[ $# -ge 2 ]] || usage; PHASE=$2; shift 2 ;;
    --serial) [[ $# -ge 2 ]] || usage; SERIAL=$2; shift 2 ;;
    --expect) [[ $# -ge 2 ]] || usage; EXPECT=$(realpath "$2"); shift 2 ;;
    --keep) KEEP=1; shift ;;
    --no-install) INSTALL=0; shift ;;
    *) usage ;;
  esac
done
PHASE=${PHASE:-both}
case $PHASE in
  image) EXPECT=${EXPECT:-$IMAGE_MANIFEST} ;;
  walk|unplug|both|replug) EXPECT=${EXPECT:-$STICK_MANIFEST} ;;
  *) usage ;;
esac
[[ -f "$EXPECT" ]] || {
  echo "usb-provider-smoke: no $EXPECT: run scripts/make-test-image.sh (docs/contracts/test-images.md)" >&2
  exit 1
}
if [[ "$PHASE" = replug ]] && ! grep -q "^f.*"$'\t'"$HELD"$'\t' "$EXPECT"; then
  echo "usb-provider-smoke: $EXPECT has no $HELD (docs/usb-stick.md)" >&2
  exit 1
fi
if [[ "$PHASE" = image ]] && ! [[ -f "$IMAGE" ]]; then
  echo "usb-provider-smoke: no $IMAGE: run scripts/make-test-image.sh" >&2
  exit 1
fi

if [[ -z "${ADB-}" ]] && ! command -v adb > /dev/null; then
  ADB=$HOME/.local/android/platform-tools/adb
  [[ -x "$ADB" ]] || { echo "usb-provider-smoke: no adb on PATH and none at $ADB" >&2; exit 1; }
fi
need_adb
mkdir -p "$(dirname "$LOG")"
exec > >(tee "$LOG") 2>&1
echo "usb-provider-smoke: $(date -u +%FT%TZ), $(git -C "$ROOT" rev-parse --short HEAD), phase $PHASE"

TTY=0
if [[ -t 0 ]] && [[ -r /dev/tty ]]; then TTY=1; fi
say() { echo "usb-provider-smoke: >>> OWNER: $*"; }
ask() {
  say "$*"
  if [[ "$TTY" -eq 1 ]]; then read -r -p "usb-provider-smoke: press Enter to go on " < /dev/tty; fi
}
# The owner's yes or no to @*; fails on anything but y.
confirm() {
  local answer
  say "$*"
  read -r -p "usb-provider-smoke: y or n: " answer < /dev/tty
  [[ "$answer" = y ]]
}

if [[ -z "$SERIAL" ]]; then
  devices=$("$ADB" devices | sed '1d;/^$/d')
  if [[ "$(grep -c . <<<"$devices")" -ne 1 ]] || ! grep -q $'\tdevice$' <<<"$devices"; then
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
CHECKED=0
cleanup() {
  local status=0
  if [[ "$CHECKED" -eq 1 ]]; then
    if as_app rm -f "${CHECK_FILES[@]}"; then
      echo "usb-provider-smoke: the self-check's files removed from the app"
    else
      echo "usb-provider-smoke: FAIL: could not remove the self-check's files of $PKG"
      status=1
    fi
  fi
  if [[ "$PUSHED" -eq 1 ]] && [[ "$KEEP" -eq 0 ]]; then
    "$ADB" shell am force-stop "$PKG" || status=1
    as_app rm -f files/smoke.img || status=1
    if grep -qx smoke.img <<<"$(as_app ls files)"; then status=1; fi
    if [[ "$status" -eq 0 ]]; then
      echo "usb-provider-smoke: the image root closed (app stopped), smoke.img removed"
    else
      echo "usb-provider-smoke: FAIL: could not remove files/smoke.img of $PKG"
    fi
  fi
  if [[ "$INSTALL" -eq 0 ]] || [[ "$KEEP" -eq 1 ]]; then
    echo "usb-provider-smoke: $PKG left installed"
  elif "$ADB" uninstall "$PKG" > /dev/null; then
    echo "usb-provider-smoke: $PKG uninstalled"
  else
    echo "usb-provider-smoke: FAIL: could not uninstall $PKG; remove it with: adb uninstall $PKG"
    status=1
  fi
  [[ "$status" -eq 0 ]] || exit 1
}
if [[ "$INSTALL" -eq 1 ]]; then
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
# The question for notifications would lie over the app. Android below 13 has no such permission.
"$ADB" shell pm grant "$PKG" android.permission.POST_NOTIFICATIONS > /dev/null 2>&1 || true
# @@ until it succeeds, for up to RETRY_S seconds: adb over Wi-Fi may drop for a while.
retry() {
  local end=$((SECONDS + RETRY_S))
  until "$@"; do
    [[ "$SECONDS" -lt "$end" ]] || return 1
    sleep 1
  done
}
# The app's pid, empty if it has no process; fails if adb does not answer.
app_pid_now() {
  local out
  out=$(timeout "$ADB_CALL_S" "$ADB" shell "pidof $PKG; echo answered" 2> /dev/null | tr -d '\r') || return 1
  [[ "$out" = *answered ]] || return 1
  head -n 1 <<<"$out" | sed 's/^answered$//'
}
app_pid() { retry app_pid_now; }
device_now() { "$ADB" shell "date '+%m-%d %H:%M:%S.000'"; }

fail=0
problem() { echo "usb-provider-smoke: FAIL: $*"; fail=1; }

# The app's lines since @1 (device time).
app_log() { timeout "$ADB_CALL_S" "$ADB" logcat -d -v brief -T "$1" -s "$TAG" | sed '/^-----/d'; }

# Wait up to @2 seconds from @1 (device time) for a log line matching @3, or an error unless @4 is
# set; sets line (empty: neither in time).
wait_log() {
  line=
  local lines
  for _ in $(seq "$2"); do
    lines=$(app_log "$1")
    line=$(grep -E "$3" <<<"$lines" | head -n 1 || true)
    [[ -n "$line" ]] && return
    if [[ -z "${4-}" ]]; then
      line=$(grep -E '^E/' <<<"$lines" | head -n 1 || true)
      [[ -n "$line" ]] && return
    fi
    sleep 1
  done
}

# The app alive SETTLE_S seconds on as pid @2, no crash since @1; its log printed.
check_alive() {
  sleep "$SETTLE_S"
  local now crashes
  if ! now=$(app_pid); then
    problem "adb does not answer: whether the app is alive ${SETTLE_S} s later is not known"
  elif [[ -z $2 || $now != "$2" ]]; then
    problem "the app is not alive as pid ${2:-unknown} ${SETTLE_S} s later (now: ${now:-none})"
  fi
  crashes=$("$ADB" logcat -d -b crash -T "$1") || problem "the crash log could not be read"
  crashes=$(sed '/^-----/d' <<<"$crashes" | grep -F "$PKG" || true)
  if [[ -n "$crashes" ]]; then
    printf '%s\n' "$crashes" | sed 's/^/  crash: /'
    problem "the app crashed"
  fi
  app_log "$1" | sed 's/^/  logcat: /' || problem "the app's log could not be read"
}

# EXPECT as the provider shows the tree (documents-provider.md): a symlink by a relative target
# below the root, through at most 40 symlinks, as the file it ends in; any other symlink left out.
# A symlink to a directory fails: the comparison does not expand it (no test tree has one).
provider_view() {
  LC_ALL=C awk -F '\t' -v OFS='\t' '
    function norm(p,   n, i, part, out, k) {
      n = split(p, part, "/"); k = 0
      for (i = 1; i <= n; i++) {
        if (part[i] == "" || part[i] == ".") continue
        if (part[i] == "..") { if (k == 0) return ""; k--; continue }
        out[++k] = part[i]
      }
      p = ""
      for (i = 1; i <= k; i++) p = p (i > 1 ? "/" : "") out[i]
      return p
    }
    { line[NR] = $0; type[$4] = $1; row[$4] = $0; target[$4] = $5; path[NR] = $4 }
    END {
      for (r = 1; r <= NR; r++) {
        p = path[r]
        if (type[p] != "l") { print line[r]; continue }
        q = p
        for (hops = 0; hops <= 40 && type[q] == "l"; hops++) {
          if (substr(target[q], 1, 1) == "/") { q = ""; break }
          d = q; sub(/\/?[^\/]*$/, "", d)
          q = norm((d == "" ? "" : d "/") target[q])
          if (q == "") break
        }
        if (q == "" || !(q in type) || type[q] == "l") continue
        if (type[q] == "d") { print "provider_view: " p ": a symlink to a directory" > "/dev/stderr"; exit 1 }
        split(row[q], f, "\t"); print "f", f[2], f[3], p, "-"
      }
    }' "$1" | LC_ALL=C sort -t $'\t' -k4,4
}

# The self-check of root @1 started in the app, with the extras @2...; sets check_since.
start_check() {
  local root=$1
  shift
  CHECKED=1
  as_app rm -f "${CHECK_FILES[@]}"
  check_since=$(device_now)
  "$ADB" shell am start -W --activity-multiple-task -n "$PKG/.DebugImageActivity" --es check "$root" "$@" |
    sed 's/^/  am: /'
}

# The ended self-check's manifest and result pulled to $OUT.@1.*.
pull_check() {
  "$ADB" exec-out run-as "$PKG" cat files/selfcheck.manifest > "$OUT.$1.manifest" &&
    "$ADB" exec-out run-as "$PKG" cat files/selfcheck.result > "$OUT.$1.result" &&
    sed 's/^/  result: /' "$OUT.$1.result"
}

# The self-check of root @1 run in the app; its manifest and result pulled to $OUT.@2.*. Sets
# check_status to ok, failed (the check said so; its result pulled) or none (nothing logged).
run_check() {
  start_check "$1"
  wait_log "$check_since" "$TIMEOUT_S" "^[IE]/abfs.*selfcheck $1: (done|failed): " errors-too
  check_status=none
  case $line in
    I/*) check_status=ok ;;
    E/*selfcheck*) check_status=failed ;;
    E/*) echo "usb-provider-smoke: the app logged an error: ${line#*: }"; return ;;
    *) echo "usb-provider-smoke: no end of the self-check logged within $TIMEOUT_S s"; return ;;
  esac
  echo "usb-provider-smoke: self-check: ${line#*: }"
  pull_check "$2"
}

# The self-check of root @1 after it opened (@2 names the pulled files): everything as wanted.
check_provider() {
  run_check "$1" "$2"
  [[ "$check_status" = ok ]] || { problem "the self-check did not pass"; return; }
  local result=$OUT.$2.result modes
  root_title=$(sed -n 's/^title\t//p' "$result")
  grep -qx $'root flags\t18' "$result" ||
    problem "the root's flags are not FLAG_LOCAL_ONLY | FLAG_SUPPORTS_IS_CHILD (18) only"
  grep -qx $'document flags\t0' "$result" || problem "a document has flags"
  modes=$(grep '^mode ' "$result" || true)
  grep -q $'^mode w\t' <<<"$modes" || problem "mode \"w\" was not tried"
  if grep -v $'\trefused\tjava.lang.UnsupportedOperationException: ' <<<"$modes"; then
    problem "a write mode was not refused with UnsupportedOperationException (above)"
  else
    echo "usb-provider-smoke: ok: modes $(cut -f1 <<<"$modes" | sed 's/^mode //' | paste -sd ' ')" \
      "refused with UnsupportedOperationException"
  fi
  if grep -qx "tree documents"$'\t'"$(sed -n 's/^entries\t//p' "$result")" "$result"; then
    echo "usb-provider-smoke: ok: every document allowed through the root's tree URI"
  else
    problem "not every document was allowed through the root's tree URI"
  fi
  if grep -q $'^tree outside result\trefused\tjava.lang.SecurityException: ' "$result"; then
    echo "usb-provider-smoke: ok: $(sed -n 's/^tree outside\t//p' "$result"): refused (SecurityException)"
  else
    problem "a document outside a subdirectory's tree was not refused with SecurityException"
  fi
  if diff <(provider_view "$EXPECT") "$OUT.$2.manifest" > "$OUT.$2.diff"; then
    echo "usb-provider-smoke: ok: $(wc -l < "$OUT.$2.manifest") entries through the provider" \
      "equal $EXPECT (as the provider shows it)"
  else
    sed 's/^/  diff: /' "$OUT.$2.diff"
    problem "the provider's tree differs from $EXPECT (diff above: < expected, > the provider)"
  fi
}

# With a terminal, the owner's own look in the system file picker; @1 names the root as it shows.
look_by_hand() {
  [[ "$TTY" -eq 1 ]] || return 0
  if confirm "open the Files app (menu: the roots). Is \"$1\" listed, do its folders open, and" \
    "does hello.txt show its text?"; then
    echo "usb-provider-smoke: ok: by hand in the picker: \"$1\" listed, folders and hello.txt open"
  else
    problem "by hand in the picker: \"$1\" not as expected (owner)"
  fi
}

phase_image() {
  echo "usb-provider-smoke: == phase image =="
  "$ADB" shell am force-stop "$PKG"
  PUSHED=1
  "$ADB" shell -T "run-as $PKG sh -c 'mkdir -p files && cat > files/smoke.img'" < "$IMAGE"
  local want have
  want=$(sha256sum < "$IMAGE" | cut -d' ' -f1)
  have=$(as_app sha256sum files/smoke.img | cut -d' ' -f1)
  [[ "$have" = "$want" ]] || { problem "smoke.img pushed as $have, not $want"; return; }
  echo "usb-provider-smoke: smoke.img pushed, sha256 $have"
  local since pid
  since=$(device_now)
  "$ADB" shell am start -W -n "$PKG/.DebugImageActivity" --es image smoke.img | sed 's/^/  am: /'
  wait_log "$since" "$IMAGE_TIMEOUT_S" '^I/abfs.*image:smoke\.img: opened, root '
  pid=$(app_pid) || problem "adb does not answer: the app's pid is not known"
  check_alive "$since" "$pid"
  case $line in
    I/*) echo "usb-provider-smoke: ok: ${line#*: }" ;;
    E/*) problem "the image did not open: ${line#*: }"; return ;;
    *) problem "no open logged within $IMAGE_TIMEOUT_S s"; return ;;
  esac
  check_provider "$(sed -n 's/.*opened, root //p' <<<"$line" | tr -d '\r')" image
}

# Set by open_stick: the stick's root id. Set by check_provider: the root's name in the picker.
ROOT_ID=
root_title=
# The stick opened in a fresh app process.
open_stick() {
  "$ADB" shell am force-stop "$PKG"
  # Before the prompt: Android itself offers to start the app when the stick is plugged in, which
  # may open it before the owner presses Enter.
  local since pid
  since=$(device_now)
  if [[ "$TTY" -eq 1 ]]; then
    ask "plug the stick in (OTG adapter), if it is not. If Android offers to set up or format it," \
      "dismiss it, never accept (G30)."
  else
    say "no terminal: the stick is taken as plugged in already"
  fi
  "$ADB" shell am start -W -n "$PKG/.MainActivity" | sed 's/^/  am: /'
  say "if the tablet asks whether bcachefs reader may use or handle the USB device, agree" \
    "(\"Allow\" or \"OK\")"
  wait_log "$since" "$TIMEOUT_S" '^I/abfs.*usb:.*: opened, root '
  pid=$(app_pid) || problem "adb does not answer: the app's pid is not known"
  check_alive "$since" "$pid"
  case $line in
    I/*) echo "usb-provider-smoke: ok: ${line#*: }" ;;
    E/*) problem "the stick did not open: ${line#*: }"; return ;;
    *) problem "no open logged within $TIMEOUT_S s"; return ;;
  esac
  ROOT_ID=$(sed -n 's/.*opened, root //p' <<<"$line" | tr -d '\r')
}

phase_walk() {
  echo "usb-provider-smoke: == phase walk =="
  open_stick
  [[ -n "$ROOT_ID" ]] || return 0
  check_provider "$ROOT_ID" walk
  look_by_hand "${root_title:-$ROOT_ID}"
}

phase_unplug() {
  echo "usb-provider-smoke: == phase unplug =="
  if [[ -z "$ROOT_ID" ]]; then
    say "the stick must be plugged in"
    phase_walk
    [[ -n "$ROOT_ID" ]] || return
  fi
  local pulled pid t0
  pid=$(app_pid) || problem "adb does not answer: the app's pid is not known"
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
  run_check "$ROOT_ID" unplug
  if [[ "$check_status" = failed ]] && grep -q '^roots' "$OUT.unplug.result" &&
    ! grep -q "^roots.*$ROOT_ID" "$OUT.unplug.result"; then
    echo "usb-provider-smoke: ok: root $ROOT_ID no longer listed by the provider"
  else
    problem "root $ROOT_ID still listed by the provider, or the self-check did not say"
  fi
  if [[ "$TTY" -eq 1 ]]; then
    if confirm "in the Files app, is \"${root_title:-$ROOT_ID}\" gone from the roots?"; then
      echo "usb-provider-smoke: ok: by hand in the picker: the root is gone"
    else
      problem "by hand in the picker: the root is still listed (owner)"
    fi
  fi
}

# The app's errors in lines since the unplug that are not shown yet (shown counts them), and what to
# do: a failed open of the stick, which the check would only wait on. Left out: the old descriptor's
# own errors, and queries of other apps for documents of the closed root (NotFound).
show_open_errors() {
  local errors
  errors=$(sed -n '/: step: unplugged/,$p' <<<"$lines" |
    grep -E '^E/' | grep -vE '^E/abfs[^:]*: (Gone: handle |NotFound: |release: |selfcheck )' |
    tail -n +$((shown + 1)) || true)
  [[ -n "$errors" ]] || return 0
  shown=$((shown + $(wc -l <<<"$errors")))
  printf '%s\n' "$errors" | sed 's/^/  error: /'
  say "the app logged the error above; the stick may not have opened. Leave it in and open the app" \
    "bcachefs reader by its icon again; if that does not help, plug the stick in again. Still waiting."
}

# Wait for the replug check to log @1, in the app process @2; fails, saying why, on anything else.
# A failed adb call is tried again until the time is up: adb may drop when the stick goes in. Sets
# lines, the app's log up to then.
replug_step() {
  local end=$((SECONDS + TIMEOUT_S)) now adb_ok
  while true; do
    adb_ok=1
    if lines=$(app_log "$check_since" 2> /dev/null); then
      line=$(grep -E "^[IE]/abfs.*selfcheck $ROOT_ID: ($1|done: |failed: )" <<<"$lines" | head -n 1 || true)
      case $line in
        I/*": $1"*) echo "usb-provider-smoke: ok: ${line#*: }"; return 0 ;;
        E/*) problem "${line#*: }"; return 1 ;;
        I/*) problem "the installed app has no replug check: install $APP_APK_DEBUG"; return 1 ;;
      esac
      [[ "$1" != "step: replugged" ]] || show_open_errors
    else
      adb_ok=0
    fi
    if ! now=$(app_pid_now); then
      adb_ok=0
    elif [[ "$now" != "$2" ]]; then
      problem "the app's process ended during the check (pid $2, now ${now:-none}): nothing is" \
        "proved about a file held open over the replug"
      return 1
    fi
    if [[ "$SECONDS" -ge "$end" ]]; then
      if [[ "$adb_ok" -eq 1 ]]; then
        problem "\"$1\" not logged within $TIMEOUT_S s"
      else
        problem "\"$1\" not seen within $TIMEOUT_S s, and adb does not answer: connect it again"
      fi
      return 1
    fi
    sleep 1
  done
}

# The app's own word for the EIO the check got between its steps @1 and @2, in lines: a read of a
# handle whose volume has closed (registry.rs). The app logs it before the check logs @2, as the
# read returns only then. Sets handles, those named; fails if none is: the EIO had another cause.
closed_handles() {
  local between
  between=$(sed -n "/: step: $1/,/: step: $2/p" <<<"$lines")
  handles=$(sed -nE 's/^E\/abfs[^:]*: Gone: handle ([0-9]+): its volume was closed.*/\1/p' <<<"$between" | sort -u)
  [[ -z "$handles" ]] || return 0
  grep '^E/' <<<"$between" | sed 's/^/  error: /' || true
  problem "the old descriptor failed after \"$1\", but the app did not log that its volume was closed" \
    "(its errors above, if any): another error, such as a read in flight at the pull, proves" \
    "nothing; run the phase again"
  return 1
}

# The check's steps, each with what the owner does next (the 5 minutes: ProviderCheck's WAIT_MS); stops at the first that fails.
replug_steps() {
  local lines='' handles unplugged both shown=0
  replug_step "step: holding $HELD" "$1" || return 0
  say "UNPLUG THE STICK NOW (within 5 minutes; the tablet stays unlocked), and wait for the next line here before plugging it in again"
  replug_step "step: unplugged" "$1" || return 0
  closed_handles "holding $HELD" unplugged || return 0
  unplugged=$handles
  say "PLUG THE SAME STICK IN AGAIN NOW (it must be open within 5 minutes; keep the tablet" \
    "unlocked). The tablet asks whether to open bcachefs reader for the" \
    "USB device: tap \"OK\" (in a list of apps: bcachefs reader, just once). If it asks nothing" \
    "within 10 s, open the app bcachefs reader by its icon and tap \"Allow\" or \"OK\"." \
    "Do not close the app or swipe it away; never accept to set up or format the stick (G30)."
  replug_step "step: replugged" "$1" || return 0
  closed_handles unplugged replugged || return 0
  # Another app may hold a descriptor of the stick too: one handle in both is the check's.
  both=$(comm -12 <(echo "$unplugged") <(echo "$handles"))
  if [[ -z "$both" ]]; then
    problem "the closed handle read after the replug (${handles//$'\n'/ }) is not the one read after" \
      "the unplug (${unplugged//$'\n'/ })"
    return 0
  fi
  say "leave the stick in: $HELD is read whole"
  replug_step "done: ok" "$1" || return 0
  retry pull_check replug || { problem "adb does not answer: the check's result was not pulled"; return 0; }
  if diff <(awk -F '\t' -v p="$HELD" '$4 == p' "$EXPECT") "$OUT.replug.manifest"; then
    echo "usb-provider-smoke: ok: $HELD opened again by the same document id, its bytes as in $EXPECT"
  else
    problem "$HELD opened again differs from $EXPECT (diff above: < expected, > the provider)"
  fi
  if [[ "$(grep -cxE $'old descriptor after (unplug|replug)\tEIO' "$OUT.replug.result")" -eq 2 ]]; then
    echo "usb-provider-smoke: ok: the old descriptor failed with EIO after the unplug and after the replug," \
      "each time because its volume was closed (handle ${both//$'\n'/ })"
  else
    problem "the result does not say that the old descriptor failed twice with EIO"
  fi
}

phase_replug() {
  echo "usb-provider-smoke: == phase replug =="
  say "keep the tablet's screen on and unlocked until this phase ends"
  open_stick
  [[ -n "$ROOT_ID" ]] || return 0
  local pid
  pid=$(app_pid) || problem "adb does not answer: the app's pid is not known"
  start_check "$ROOT_ID" --es held "$HELD"
  replug_steps "$pid"
  check_alive "$check_since" "$pid"
  # jni.rs logs a handle's failed release so.
  local lines
  if ! lines=$(retry app_log "$check_since"); then
    problem "the app's log could not be read: whether a release failed is not known"
  elif grep -E '^E/abfs[^:]*: release: ' <<<"$lines"; then
    problem "releasing a descriptor logged an error (above)"
  elif [[ "$fail" -eq 0 ]]; then
    echo "usb-provider-smoke: ok: no release error seen in the app's log, the same process (pid $pid) throughout"
  fi
}

case $PHASE in
  image) phase_image ;;
  replug) phase_replug ;;
  walk) phase_walk ;;
  unplug) phase_unplug ;;
  both)
    phase_walk
    [[ "$fail" -ne 0 ]] || phase_unplug ;;
esac

if [[ "$fail" -ne 0 ]]; then
  echo "usb-provider-smoke: FAILED (log $LOG)"
  exit 1
fi
echo "usb-provider-smoke: passed (log $LOG)"
