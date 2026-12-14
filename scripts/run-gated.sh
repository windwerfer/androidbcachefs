#!/bin/bash
# scripts/run-gated.sh — start a Claude Code session only when usage
# allows it, watch usage while it runs, and wrap the session up cleanly
# if a cap is reached.
#
# usage:
#   [WEEKLY_CAP=0.85 CAP_UNTIL_EPOCH=<epoch>] \
#   [FIVE_START=0.60 FIVE_STOP=0.80 FIVE_WRAPUP_STOP=0.90] \
#   [WATCH_INTERVAL=60 STOP_GRACE=30 TERM_GRACE=10 WRAPUP_TIMEOUT=600] \
#   run-gated.sh <name> <prompt-file>
#
# Environment
#   WEEKLY_CAP         seven_day start/stop cap. Default 0.40. Only applied
#                      while now < CAP_UNTIL_EPOCH (otherwise 0.40).
#   CAP_UNTIL_EPOCH    unix time; required for WEEKLY_CAP to take effect.
#   FIVE_START         do not start if five_hour >= this. Default 0.60.
#   FIVE_STOP          end the session if five_hour >= this. Default 0.80.
#                      FIVE_STOP=0.85 is allowed only for sessions the
#                      manager knows will be small.
#   FIVE_WRAPUP_STOP   kill the wrap-up if five_hour >= this. Default 0.90.
#   WATCH_INTERVAL     seconds between fallback usage probes, and the
#                      maximum age of a stream reading before a fallback
#                      probe is attempted. Default 60.
#   STOP_GRACE         seconds to wait after SIGINT before SIGTERM. Default 30.
#   TERM_GRACE         seconds to wait after SIGTERM before SIGKILL. Default 10.
#   WRAPUP_TIMEOUT     max seconds for the wrap-up resume. Default 600.
#
# Exit codes
#   0  session finished; no NEED_MANAGER
#   2  pre-start usage probe failed
#   3  weekly cap already reached; session not started
#   4  five-hour window already >= FIVE_START; session not started
#   5  NEED_MANAGER in the session (or wrap-up) result, or in the newest
#      HANDOFF.md section (up to the first "---" line)
#   6  stopped at a usage limit (watchdog or 429 / usage_limit_reached)
#      and the wrap-up finished
#   7  stopped at a usage limit but the wrap-up failed or was killed
#
# Usage sources
#   Before start, and as a fallback if the live session has not emitted a
#   fresh reading for WATCH_INTERVAL seconds, a short Haiku "say ok" probe
#   (the cheapest call the CLI documents). Probe failures during a running
#   session are logged and retried; they do not stop the session.
#
#   While a session runs, the primary source is the `rate_limit_event`
#   records on the session's own `--output-format stream-json --verbose`
#   stream (`rate_limit_info.unifiedWindows.{five_hour,seven_day}.utilization`).
#   Those events cost no extra tokens. There is no `claude usage` command
#   and no other documented token-free endpoint.
#
# Watchdog and wrap-up
#   The session is started with a fresh `--session-id <uuid>`. When
#   five_hour >= FIVE_STOP, seven_day >= WEEKLY_CAP, the stream reports a
#   rejected rate limit, or the result is a 429 / usage_limit_reached,
#   the script sends SIGINT, then SIGTERM, then SIGKILL, and resumes the
#   same session with a short wrap-up prompt: no new work; commit finished
#   work; leave half-done changes uncommitted (do not stash) and list them
#   in HANDOFF.md; update HANDOFF.md and log/devlog.md; stop.
#
# Outputs under prompts/<name>.* (json/err/stream/wrapup are gitignored):
#   .json .err .stream.jsonl .session-id
#   and on a usage stop: .wrapup.json .wrapup.err .wrapup.stream.jsonl
#   .stop-reason
set -euo pipefail

ROOT=${ROOT:-$(cd "$(dirname "$0")/.." && pwd)}
if [ -z "${RUN_GATED_COPY:-}" ]; then
  RUN_GATED_COPY=$(mktemp /var/tmp/run-gated.XXXXXX)
  cp "$0" "$RUN_GATED_COPY"
  export ROOT RUN_GATED_COPY
  exec bash "$RUN_GATED_COPY" "$@"
fi
trap 'rm -f "$RUN_GATED_COPY"' EXIT

N=${1:?name}
PR=${2:?prompt-file}
OUT=$ROOT/prompts
WC=0.40
if [ -n "${WEEKLY_CAP:-}" ] && [ -n "${CAP_UNTIL_EPOCH:-}" ] && [ "$(date +%s)" -lt "$CAP_UNTIL_EPOCH" ]; then
  WC=$WEEKLY_CAP
fi
FS=${FIVE_START:-0.60}
FIVE_STOP=${FIVE_STOP:-0.80}
FIVE_WRAPUP_STOP=${FIVE_WRAPUP_STOP:-0.90}
WATCH_INTERVAL=${WATCH_INTERVAL:-60}
STOP_GRACE=${STOP_GRACE:-30}
TERM_GRACE=${TERM_GRACE:-10}
WRAPUP_TIMEOUT=${WRAPUP_TIMEOUT:-600}
ALLOWED_TOOLS="Bash Edit Write Read Glob Grep MultiEdit TodoWrite"

log() { printf '%s %s\n' "$(date -Is)" "$*"; }

# True if numeric $1 >= $2. Empty $1 is treated as 0 (does not trip a cap).
ge() { awk -v a="${1:-}" -v b="${2:-0}" 'BEGIN{exit !(a+0>=b+0)}'; }

new_uuid() { python3 -c 'import uuid; print(uuid.uuid4())'; }

# Parse utilization of window $2 (five_hour|seven_day) from a unifiedWindows
# JSON object, a rate_limit_event line, or the legacy grep snippet.
util() {
  local blob=$1 window=$2 val=
  val=$(printf '%s\n' "$blob" | jq -r --arg w "$window" '
    if type == "object" then
      if .rate_limit_info.unifiedWindows[$w].utilization != null then
        .rate_limit_info.unifiedWindows[$w].utilization
      elif .[$w].utilization != null then
        .[$w].utilization
      else empty end
    else empty end
  ' 2>/dev/null || true)
  if [ -z "$val" ]; then
    val=$(printf '%s\n' "$blob" | grep -o "\"$window\":{\"utilization\":[0-9.]*" | grep -o '[0-9.]*$' || true)
  fi
  printf '%s' "$val"
}

# One Haiku "say ok" call. Prints the last unifiedWindows JSON object, or nothing.
probe() {
  local out
  out=$(cd /tmp && timeout 90 claude -p "say ok" --output-format stream-json --verbose --model haiku 2>/dev/null || true)
  if [ -z "$out" ]; then
    return 0
  fi
  printf '%s\n' "$out" | jq -sc 'map(select(.type=="rate_limit_event") | .rate_limit_info.unifiedWindows) | last // empty' 2>/dev/null || true
}

read_kv() {
  # usage: read_kv file key
  local file=$1 key=$2
  [ -f "$file" ] || return 0
  grep -m1 "^${key}=" "$file" 2>/dev/null | cut -d= -f2- || true
}

write_usage() {
  local five=$1 seven=$2 rl=$3 src=$4 dest=$5
  local prev
  if [ -z "$five" ]; then
    five=$(read_kv "$dest" five_hour)
  fi
  if [ -z "$seven" ]; then
    seven=$(read_kv "$dest" seven_day)
  fi
  prev="${dest}.tmp.$$"
  {
    printf 'five_hour=%s\n' "$five"
    printf 'seven_day=%s\n' "$seven"
    printf 'rl_status=%s\n' "$rl"
    printf 'updated=%s\n' "$(date +%s)"
    printf 'source=%s\n' "$src"
  } > "$prev"
  mv "$prev" "$dest"
}

# Consume new complete lines from a stream-json file. Updates usage and
# copies the latest result event to $3. Uses/updates the line counter in $4.
consume_stream() {
  local stream=$1 usage=$2 json=$3 countfile=$4
  local start total line typ five seven rl
  [ -f "$stream" ] || return 0
  start=0
  if [ -f "$countfile" ]; then
    start=$(cat "$countfile")
    [ -n "$start" ] || start=0
  fi
  total=$(wc -l < "$stream" | tr -d ' ')
  if [ "$total" -le "$start" ]; then
    return 0
  fi
  while IFS= read -r line; do
    [ -z "$line" ] && continue
    typ=$(printf '%s\n' "$line" | jq -r '.type // empty' 2>/dev/null || true)
    case "$typ" in
      rate_limit_event)
        five=$(util "$line" five_hour)
        seven=$(util "$line" seven_day)
        rl=$(printf '%s\n' "$line" | jq -r '.rate_limit_info.status // empty' 2>/dev/null || true)
        write_usage "$five" "$seven" "$rl" stream "$usage"
        log "stream five_hour=${five:-?} seven_day=${seven:-?} status=${rl:-?}"
        ;;
      result)
        printf '%s\n' "$line" > "$json"
        ;;
    esac
  done < <(sed -n "$((start + 1)),${total}p" "$stream")
  printf '%s\n' "$total" > "$countfile"
}

# After the writer exits, include a last line that has no trailing newline.
finalize_stream() {
  local stream=$1 usage=$2 json=$3 countfile=$4
  if [ -f "$stream" ] && [ -s "$stream" ]; then
    # If the file does not end in a newline, append one so wc -l sees the last record.
    if [ "$(tail -c 1 "$stream" | wc -l | tr -d ' ')" -eq 0 ]; then
      printf '\n' >> "$stream"
    fi
  fi
  consume_stream "$stream" "$usage" "$json" "$countfile"
}

result_is_usage_limit() {
  local f=$1 st err typ res
  [ -f "$f" ] || return 1
  st=$(jq -r '.api_error_status // empty' "$f" 2>/dev/null || true)
  err=$(jq -r '.api_error // empty' "$f" 2>/dev/null || true)
  typ=$(jq -r '.api_error_type // empty' "$f" 2>/dev/null || true)
  res=$(jq -r '.result // empty' "$f" 2>/dev/null || true)
  [ "$st" = "429" ] && return 0
  [ "$err" = "usage_limit_reached" ] && return 0
  [ "$typ" = "rate_limit_error" ] && return 0
  printf '%s\n' "$res" | grep -qiE 'usage_limit_reached|hit your ([0-9]-hour|five-hour|5-hour|weekly) limit' && return 0
  return 1
}

# True if pid exists and is not a zombie. Does not reap; the caller waits.
still_running() {
  local pid=$1 st
  [ -d "/proc/$pid" ] || return 1
  st=$(awk '/^State:/{print $2}' "/proc/$pid/status" 2>/dev/null || true)
  [ -n "$st" ] && [ "$st" != "Z" ]
}

# Send SIGINT, then SIGTERM, then SIGKILL to a process group (setsid leader).
# Does not reap; the caller must wait to collect the exit status.
graceful_stop() {
  local pid=$1 reason=$2 i=0
  log "stopping pid=$pid reason=$reason"
  if ! still_running "$pid"; then
    return 0
  fi
  kill -INT -- "-$pid" 2>/dev/null || kill -INT "$pid" 2>/dev/null || true
  i=0
  while still_running "$pid" && [ "$i" -lt "$STOP_GRACE" ]; do
    sleep 1
    i=$((i + 1))
  done
  if still_running "$pid"; then
    log "SIGTERM after ${STOP_GRACE}s"
    kill -TERM -- "-$pid" 2>/dev/null || kill -TERM "$pid" 2>/dev/null || true
    i=0
    while still_running "$pid" && [ "$i" -lt "$TERM_GRACE" ]; do
      sleep 1
      i=$((i + 1))
    done
  fi
  if still_running "$pid"; then
    log "SIGKILL"
    kill -KILL -- "-$pid" 2>/dev/null || kill -KILL "$pid" 2>/dev/null || true
    i=0
    while still_running "$pid" && [ "$i" -lt 5 ]; do
      sleep 1
      i=$((i + 1))
    done
  fi
}

# Watch pid $1 until it exits. Stop it if usage crosses $2 / $3 or the
# stream reports a rejected rate limit. Fallback-probe failures are logged
# and retried; they do not stop the session.
# Writes a reason to $5 when it stops the process.
watch_until() {
  local pid=$1 stop_f=$2 stop_w=$3 usage=$4 reason_file=$5 stream=$6 json=$7 countfile=$8
  local started last_probe now five seven rl src updated age
  started=$(date +%s)
  last_probe=$started
  while still_running "$pid"; do
    consume_stream "$stream" "$usage" "$json" "$countfile"
    five=$(read_kv "$usage" five_hour)
    seven=$(read_kv "$usage" seven_day)
    rl=$(read_kv "$usage" rl_status)
    src=$(read_kv "$usage" source)
    updated=$(read_kv "$usage" updated)
    now=$(date +%s)
    age=999999
    if [ -n "$updated" ]; then
      age=$((now - updated))
    fi
    # Fallback probe if we have no fresh stream reading.
    if [ "$age" -ge "$WATCH_INTERVAL" ] && [ $((now - last_probe)) -ge "$WATCH_INTERVAL" ]; then
      last_probe=$now
      log "fallback probe (last reading ${age}s old, source=${src:-none})"
      if P=$(probe) && [ -n "$P" ] && [ "$P" != "null" ]; then
        five=$(util "$P" five_hour)
        seven=$(util "$P" seven_day)
        write_usage "$five" "$seven" "" probe "$usage"
        log "probe five_hour=${five:-?} seven_day=${seven:-?}"
      else
        log "fallback probe failed (will retry)"
      fi
      five=$(read_kv "$usage" five_hour)
      seven=$(read_kv "$usage" seven_day)
    fi
    if [ "$rl" = "rejected" ]; then
      printf '%s\n' "rate_limit rejected five_hour=${five:-?} seven_day=${seven:-?}" > "$reason_file"
      graceful_stop "$pid" "$(cat "$reason_file")"
      return 0
    fi
    if [ -n "$five" ] && ge "$five" "$stop_f"; then
      printf '%s\n' "five_hour=$five >= $stop_f seven_day=${seven:-?}" > "$reason_file"
      graceful_stop "$pid" "$(cat "$reason_file")"
      return 0
    fi
    if [ -n "$seven" ] && ge "$seven" "$stop_w"; then
      printf '%s\n' "seven_day=$seven >= $stop_w five_hour=${five:-?}" > "$reason_file"
      graceful_stop "$pid" "$(cat "$reason_file")"
      return 0
    fi
    sleep 1
  done
}

need_manager() {
  local f
  for f in "$@"; do
    if [ -f "$f" ] && grep -q 'NEED_MANAGER' "$f"; then
      return 0
    fi
  done
  # Only the newest HANDOFF section counts (up to the first "---" line).
  if awk '/^---$/{exit} {print}' "$ROOT/HANDOFF.md" 2>/dev/null | grep -q 'NEED_MANAGER'; then
    return 0
  fi
  return 1
}

WRAPUP_PROMPT=$(cat <<'EOF'
You were stopped because a usage-limit watchdog ended the session (the five-hour window or the weekly cap). Do no new work.

1. Commit any finished work in small, focused commits. Use the commit identity in AGENTS.md (Thomas Barth <windwerfer@gmail.com>) and end each commit message with a blank line and exactly these two trailers:
   Assisted-by: Claude Opus 5.5 via Claude Code (implementation)
   Assisted-by: Grok (project management and review)
2. Leave half-done changes uncommitted in the working tree. Do not stash them. List those uncommitted files in the new HANDOFF.md section so the next session can continue from the tree as it is.
3. Update HANDOFF.md with a new top section: current state, exact next step, what is committed (SHAs), and what is still uncommitted. Older sections stay.
4. Append a terse line to log/devlog.md.
5. Then stop. Do not start the next step, do not push, and do not run further implementation.
EOF
)

run_wrapup() {
  local sid=$1 stream=$2 err=$3 json=$4 usage=$5 countfile=$6 reason_file=$7
  local pid rc=0 deadline timer
  : > "$stream"
  printf '0\n' > "$countfile"
  log "wrap-up resume session=$sid"
  setsid claude -p "$WRAPUP_PROMPT" \
    --resume "$sid" \
    --permission-mode acceptEdits \
    --allowedTools "$ALLOWED_TOOLS" \
    --output-format stream-json \
    --verbose \
    > "$stream" 2> "$err" &
  pid=$!
  deadline=$(( $(date +%s) + WRAPUP_TIMEOUT ))
  # Reuse the same watchdog, with the wrap-up ceiling, plus a wall-clock cap.
  (
    while still_running "$pid"; do
      if [ "$(date +%s)" -ge "$deadline" ]; then
        printf '%s\n' "wrap-up timeout (${WRAPUP_TIMEOUT}s)" > "$reason_file"
        # The parent watchdog may also be signalling; this is the wall-clock cap.
        kill -INT -- "-$pid" 2>/dev/null || kill -INT "$pid" 2>/dev/null || true
        sleep 2
        kill -KILL -- "-$pid" 2>/dev/null || kill -KILL "$pid" 2>/dev/null || true
        exit 0
      fi
      sleep 1
    done
  ) &
  timer=$!
  watch_until "$pid" "$FIVE_WRAPUP_STOP" "$WC" "$usage" "$reason_file" "$stream" "$json" "$countfile" || true
  kill "$timer" 2>/dev/null || true
  wait "$timer" 2>/dev/null || true
  wait "$pid" 2>/dev/null && rc=0 || rc=$?
  finalize_stream "$stream" "$usage" "$json" "$countfile"
  log "wrap-up end exit=$rc"
  return "$rc"
}

# --- start gate ----------------------------------------------------------

P=$(probe)
F=$(util "$P" five_hour)
W=$(util "$P" seven_day)
log "probe five_hour=$F seven_day=$W weekly_cap=$WC five_stop=$FIVE_STOP"
[ -z "$W" ] && { echo "probe failed"; exit 2; }
if ge "$W" "$WC"; then
  echo "WEEKLY_CAP reached"
  exit 3
fi
if ge "$F" "$FS"; then
  echo "FIVE_HOUR_HIGH (>=$FS)"
  exit 4
fi

# --- session -------------------------------------------------------------

echo "$(date -Is) start $N"
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-/var/tmp/bcachefs-windows-target}
export CLAUDE_CODE_PRINT_BG_WAIT_CEILING_MS=${CLAUDE_CODE_PRINT_BG_WAIT_CEILING_MS:-3600000}
export GIT_PAGER=cat GIT_EDITOR=true
mkdir -p "$OUT" "$CARGO_TARGET_DIR"
cd "$ROOT"

SID=$(new_uuid)
STREAM=$OUT/$N.stream.jsonl
ERR=$OUT/$N.err
JSON=$OUT/$N.json
USAGE=$OUT/$N.usage
COUNT=$OUT/$N.stream.offset
STOP_REASON=$OUT/$N.stop-reason
SESSION_FILE=$OUT/$N.session-id

printf '%s\n' "$SID" > "$SESSION_FILE"
: > "$STREAM"
: > "$ERR"
rm -f "$JSON" "$USAGE" "$COUNT" "$STOP_REASON"
# Seed the usage file with the pre-start probe so the watchdog has a baseline.
write_usage "$F" "$W" "" probe "$USAGE"

log "session-id $SID"
setsid claude -p "$(cat "$PR")" \
  --session-id "$SID" \
  --permission-mode acceptEdits \
  --allowedTools "$ALLOWED_TOOLS" \
  --output-format stream-json \
  --verbose \
  > "$STREAM" 2> "$ERR" &
CLAUDE_PID=$!

watch_until "$CLAUDE_PID" "$FIVE_STOP" "$WC" "$USAGE" "$STOP_REASON" "$STREAM" "$JSON" "$COUNT" || true
wait "$CLAUDE_PID" 2>/dev/null && RC=0 || RC=$?
finalize_stream "$STREAM" "$USAGE" "$JSON" "$COUNT"
log "end $N exit=$RC session=$SID after: five_hour=$(read_kv "$USAGE" five_hour) seven_day=$(read_kv "$USAGE" seven_day)"

USAGE_STOP=0
if [ -s "$STOP_REASON" ]; then
  USAGE_STOP=1
  log "watchdog stop: $(cat "$STOP_REASON")"
fi
if result_is_usage_limit "$JSON"; then
  USAGE_STOP=1
  if [ ! -s "$STOP_REASON" ]; then
    printf '%s\n' "result 429/usage_limit_reached" > "$STOP_REASON"
  fi
  log "result reports usage limit (429 or usage_limit_reached)"
fi

WRAP_RC=0
if [ "$USAGE_STOP" -eq 1 ]; then
  if [ -z "$SID" ]; then
    log "no session-id; cannot wrap up"
    WRAP_RC=1
  else
    # A stop-reason written during wrap-up means the wrap-up itself was killed.
    MAIN_REASON=$(cat "$STOP_REASON")
    rm -f "$STOP_REASON"
    run_wrapup "$SID" \
      "$OUT/$N.wrapup.stream.jsonl" \
      "$OUT/$N.wrapup.err" \
      "$OUT/$N.wrapup.json" \
      "$OUT/$N.wrapup.usage" \
      "$OUT/$N.wrapup.offset" \
      "$STOP_REASON" || WRAP_RC=$?
    if [ -s "$STOP_REASON" ]; then
      log "wrap-up stopped: $(cat "$STOP_REASON")"
      # Restore the original reason too, after the wrap-up note.
      printf '%s\nwrap-up: %s\n' "$MAIN_REASON" "$(cat "$STOP_REASON")" > "$STOP_REASON"
      WRAP_RC=1
    else
      printf '%s\n' "$MAIN_REASON" > "$STOP_REASON"
    fi
  fi
fi

if need_manager "$JSON" "$OUT/$N.wrapup.json"; then
  echo "NEED_MANAGER detected; loop must pause"
  exit 5
fi

if [ "$USAGE_STOP" -eq 1 ]; then
  if [ "$WRAP_RC" -eq 0 ]; then
    log "stopped at usage limit, wrapped up"
    exit 6
  fi
  log "stopped at usage limit, wrap-up failed or was killed (rc=$WRAP_RC)"
  exit 7
fi
