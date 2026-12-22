#!/bin/bash
# SPDX-License-Identifier: GPL-2.0-only
# Two manager sessions on two Claude accounts share one checkout; only the holder of the turn changes files,
# commits or starts workers. The state lives in .git/manager/, the same for every worktree. Linux only (/proc).
set -euo pipefail

STALE=1200       # seconds without a sign of life after which a turn counts as abandoned
BEAT=300         # seconds between two signs of life, each followed by a usage reading
LIMIT_PAUSE=900  # seconds `wait` leaves between two readings while the turn could be taken
TICK=30          # seconds between two looks at the state, which cost nothing
READ_TIMEOUT=90  # seconds for one usage reading; well below BEAT
MAX_BAD=3        # failed readings in a row after which `hold` gives up

usage() {
  cat <<'USAGE'
usage: scripts/manager-turn.sh COMMAND

  init                     create the state file, once per clone; the turn is then free
  status                   who has the turn, since when, the last sign of life, the last note
  take [--after-crash]     take the turn; a stale one (20 minutes without a sign of life) only with
                           --after-crash. Taking your own turn again refreshes its sign of life
  release NOTE             give the turn up, with a one-line note for the next manager. The note must hold
                           the word "uncommitted" if any checkout has uncommitted changes, and the full
                           path of every worktree besides the main checkout
  hold LIMIT5H LIMITWEEK   run in the background while you hold the turn: every 5 minutes a sign of life
                           and a usage reading. Its end is the signal; the last line says what to do
  wait LIMIT5H LIMITWEEK   run in the background while the other manager works: ends when this account may
                           take the turn. It never takes it

LIMIT5H and LIMITWEEK are percentages, 1 to 100, of the 5-hour and the weekly usage window; the one reached
first counts. An account is known by the base name of CLAUDE_CONFIG_DIR (default .claude), so the two need
different ones.

exit codes:
  0   done; wait: the turn is free, run `take`
  1   something else failed, see the message
  2   wrong arguments
  3   take: refused, the other manager is alive
  4   take: refused, the turn is stale, look first and use --after-crash
  5   release: refused, the note does not name what is left over
  6   release, hold: this account does not hold the turn; wait: it already does
  7   the state file is missing, empty or damaged
  10  hold: a usage limit is reached
  11  hold: three usage readings in a row failed
  12  hold, wait: the Claude session that started it is gone
  13  hold: the turn was released or taken by someone else
  14  hold: a newer hold of this account runs
  20  wait: the turn is stale, look at the leftovers and run `take --after-crash`
USAGE
}

# finish CODE MESSAGE: the last line of output and the end.
finish() { echo "manager-turn: $2"; exit "$1"; }
die() { echo "manager-turn: $2" >&2; exit "$1"; }
bad_usage() { usage >&2; die 2 "$1"; }

now() { date +%s; }

# age EPOCH: seconds between then and now. A time in the future counts the same, so that a clock that was set
# back cannot keep a turn alive for ever.
age() {
  local seconds=$(($(now) - $1))
  echo "${seconds#-}"
}

at() { date -d "@$1" '+%F %T'; }

# --- the state: holder (empty: free), hold (the newest hold's token), since, seen, note (of the last release)

lock() {
  [[ -d $dir ]] || no_state "is missing"
  exec 9>"$dir/lock"
  flock -w 30 9 || die 1 "the lock $dir/lock is taken for 30 seconds already; try again"
}
unlock() { exec 9>&-; }

no_state() {
  die 7 "the state file $turn $1. Do not work on: make sure that no other manager is active, move a damaged file \
away, then run \`init\` and \`take\`."
}

load() {
  local text fields
  [[ -e $turn ]] || no_state "is missing"
  [[ -s $turn ]] || no_state "is empty"
  text=$(jq -r 'select(all(.holder, .hold, .note; type == "string"))
    | .holder, .hold, .since, .seen, .note + "."' \
    "$turn" 2>/dev/null) || no_state "is damaged"
  # The dot after the note keeps an empty one from being dropped as a trailing newline.
  mapfile -t fields <<<"$text"
  [[ ${#fields[@]} -eq 5 && ${fields[2]} =~ ^[0-9]{1,12}$ && ${fields[3]} =~ ^[0-9]{1,12}$ ]] ||
    no_state "is damaged"
  holder=${fields[0]} hold=${fields[1]} since=${fields[2]} seen=${fields[3]} note=${fields[4]%.}
  [[ $holder$hold$note != *[[:cntrl:]]* ]] || no_state "is damaged"
}

save() {
  local new
  new=$(mktemp "$dir/turn.XXXXXX") || die 1 "cannot write to $dir"
  if ! jq -n --arg holder "$holder" --arg hold "$hold" --arg note "$note" --argjson since "$since" \
    --argjson seen "$seen" '{$holder, $hold, $since, $seen, $note}' >"$new" || ! mv -f "$new" "$turn"; then
    rm -f "$new"
    die 1 "cannot write $turn"
  fi
}

record() { printf '%s\t%s\t%s\t%s\n' "$(at "$(now)")" "$me" "$1" "${2:-}" >>"$dir/log"; }

# --- what a manager left behind

# Sets trees (every worktree besides the main checkout) and dirty (every checkout with uncommitted changes).
find_leftovers() {
  local entry tree changes main=
  trees=() dirty=()
  while IFS= read -r -d '' entry; do
    [[ $entry == 'worktree '* ]] || continue
    tree=${entry#worktree }
    if [[ -z $main ]]; then main=$tree; else trees+=("$tree"); fi
    [[ -d $tree ]] || continue
    changes=$(GIT_OPTIONAL_LOCKS=0 git -C "$tree" status --porcelain --untracked-files=normal) ||
      die 1 "git status failed in $tree"
    [[ -z $changes ]] || dirty+=("$tree")
  done < <(git worktree list --porcelain -z)
  [[ -n $main ]] || die 1 "git worktree list failed"
}

print_leftovers() {
  local tree
  [[ -z $note ]] || printf 'note of the last release: %s\n' "$note"
  if ((${#trees[@]} + ${#dirty[@]} == 0)); then
    echo "leftovers: none"
    return
  fi
  echo "leftovers, look at them before you build on them or drop them:"
  for tree in "${trees[@]}"; do printf '  worktree %s\n' "$tree"; done
  for tree in "${dirty[@]}"; do
    printf '  uncommitted changes in %s\n' "$tree"
    GIT_OPTIONAL_LOCKS=0 git -C "$tree" status --short --untracked-files=normal | sed 's/^/    /'
  done
}

# names PATH: the note holds PATH as a word of its own.
names() { [[ " $note " == *[[:space:],\;:\(]"$1"[[:space:],\;:\)]* ]]; }

# --- the Claude session and its usage

# start_time PID: when the process started, in clock ticks since boot; fails if it is gone or a zombie.
start_time() {
  local stat fields
  { stat=$(<"/proc/$1/stat"); } 2>/dev/null || return 1
  # The name, field 2, may hold blanks and parentheses.
  read -ra fields <<<"${stat##*) }"
  [[ ${fields[0]} != [ZX] ]] || return 1
  echo "${fields[19]}"
}

parent() { sed -n 's/^PPid:[[:space:]]*//p' "/proc/$1/status"; }

# Sets watched and watched_start: the nearest process above this one that is called claude, or
# MANAGER_TURN_WATCH_PID (for the tests). The shell in between may outlive it.
find_session() {
  local pid=$PPID
  if [[ -n ${MANAGER_TURN_WATCH_PID:-} ]]; then
    pid=$MANAGER_TURN_WATCH_PID
  else
    while ((pid > 1)) && [[ $(<"/proc/$pid/comm") != claude ]]; do pid=$(parent "$pid"); done
  fi
  if ! ((pid > 1)) || ! watched_start=$(start_time "$pid"); then
    die 1 "no Claude session above this process: start it from one, in the background"
  fi
  watched=$pid
}

check_session() {
  [[ $(start_time "$watched") == "$watched_start" ]] ||
    finish 12 "SESSION GONE: the Claude session that started this has ended, so this ends too. Nothing was \
released; a new session starts with \`status\`."
}

# Sets pct5 and pctweek from one tiny request; fails if either window is missing. Outside any repository: the
# request would load the project's instructions.
read_usage() {
  local work line
  work=$(mktemp -d) || return 1
  # A request refused at a full window may still report the usage, so claude's exit code does not count.
  line=$(cd "$work" && { timeout -k 5 "$READ_TIMEOUT" claude -p 'Reply with: ok' --model haiku \
    --output-format stream-json --verbose --no-session-persistence --tools '' </dev/null 2>/dev/null || true; } |
    jq -rs 'map(select(.type == "rate_limit_event").rate_limit_info.unifiedWindows) | last
      | [.five_hour.utilization, .seven_day.utilization] | select(all(type == "number"))
      | map(. * 100 | round) | "\(.[0]) \(.[1])"' 2>/dev/null) || line=
  rm -rf -- "$work"
  if ! [[ $line =~ ^[0-9]+\ [0-9]+$ ]]; then
    echo "$(at "$(now)") no usage reading"
    return 1
  fi
  read -r pct5 pctweek <<<"$line"
  echo "$(at "$(now)") usage: 5-hour $pct5%, week $pctweek%"
}

# Sets reached to the limits that are reached; fails if none is.
at_limit() {
  reached=
  ((pct5 < limit5)) || reached="5-hour window $pct5% of $limit5%"
  ((pctweek < limitweek)) || reached="${reached:+$reached, }week $pctweek% of $limitweek%"
  [[ -n $reached ]]
}

# --- commands

cmd_init() {
  mkdir -p "$dir"
  lock
  [[ ! -e $turn ]] || die 1 "$turn exists already; \`status\` shows it"
  holder='' hold='' note='' since=$(now) seen=$(now)
  save
  record init
  finish 0 "the turn is free. Next: \`take\`."
}

cmd_status() {
  load
  echo "this account: $me"
  if [[ -z $holder ]]; then
    echo "turn: free since $(at "$since")"
  else
    echo "turn: held by $holder since $(at "$since")"
    if (($(age "$seen") < STALE)); then echo -n "alive"; else echo -n "STALE"; fi
    echo ": last sign of life $(at "$seen"), $(($(age "$seen") / 60)) minutes ago"
  fi
  [[ -z $note ]] || printf 'note of the last release: %s\n' "$note"
}

cmd_take() {
  local after_crash=$1 event=take previous
  find_leftovers
  lock
  load
  previous=$holder
  if [[ $holder == "$me" ]]; then
    event=refresh
  elif [[ -n $holder ]]; then
    (($(age "$seen") >= STALE)) ||
      die 3 "REFUSED: $holder holds the turn and is alive (last sign of life $(at "$seen")). Change nothing; run \
\`wait\` in the background."
    [[ -n $after_crash ]] ||
      die 4 "REFUSED: $holder holds the turn but gave no sign of life since $(at "$seen"). Its session probably \
ended without a release. Look at git status, git log and git worktree list, then run \`take --after-crash\`."
    event=take-after-crash
  fi
  seen=$(now)
  if [[ $event != refresh ]]; then holder=$me hold='' since=$seen; fi
  save
  record "$event" "${previous:+from $previous}"
  unlock
  print_leftovers
  [[ $event != refresh ]] ||
    finish 0 "this account ALREADY HELD the turn, since $(at "$since"); its sign of life is refreshed. If that was not \
this session, it was an earlier one that ended or another one still open: look for leftovers and ask before you go on."
  finish 0 "the turn is yours. Next: read the handoff, the backlog and git log again, and start \`hold\` in the \
background."
}

cmd_release() {
  local missing=() tree
  [[ $1 == *[![:space:]]* && $1 != *[[:cntrl:]]* ]] || bad_usage "NOTE is one line of text, not empty"
  find_leftovers
  lock
  load
  [[ $holder == "$me" ]] || die 6 "REFUSED: this account does not hold the turn (${holder:-nobody} does)"
  note=$1
  if ((${#dirty[@]})) && [[ $note != *uncommitted* ]]; then
    missing+=("the word \"uncommitted\" (changes in: ${dirty[*]})")
  fi
  for tree in "${trees[@]}"; do names "$tree" || missing+=("the worktree path $tree"); done
  if ((${#missing[@]})); then
    printf 'the note does not name: %s\n' "${missing[@]}" >&2
    die 5 "REFUSED: commit the changes and remove the worktrees, or name them in the note: the word \"uncommitted\" \
for uncommitted changes, and each worktree's full path as a word of its own."
  fi
  holder='' hold='' since=$(now) seen=$(now)
  save
  record release "$note"
  finish 0 "the turn is free. Change nothing from here on; \`wait\` in the background tells when to take it again."
}

# Ends unless this hold is still the one that counts. Call it after load.
check_mine() {
  if [[ $holder != "$me" || -z $hold ]]; then
    finish 13 "TURN OVER: the turn was released or taken since this hold started (holder now: ${holder:-nobody}). \
Change nothing unless \`status\` says that this account holds it; then start a new \`hold\`."
  fi
  [[ $hold == "$token" ]] || finish 14 "SUPERSEDED: a newer \`hold\` of this account runs. Nothing to do."
}

cmd_hold() {
  local token bad=0 last_beat
  find_session
  lock
  load
  [[ $holder == "$me" ]] || die 6 "this account does not hold the turn (${holder:-nobody} does): \`take\` it first"
  token="$(now).$$.$RANDOM"
  hold=$token
  save
  unlock
  last_beat=0
  while :; do
    check_session
    if (($(age "$last_beat") >= BEAT)); then
      lock
      load
      check_mine
      seen=$(now)
      last_beat=$seen
      save
      unlock
      if read_usage; then bad=0; else bad=$((bad + 1)); fi
      load
      check_mine
      if ((bad == 0)) && at_limit; then
        finish 10 "LIMIT REACHED: $reached. Stop the workers, commit what passes, write the handoff, then \`release\`, \
and tell the owner. Without a sign of life the \
turn counts as abandoned in less than 20 minutes; run \`take\` again to refresh it if you need longer."
      fi
      ((bad < MAX_BAD)) ||
        finish 11 "NO READING: $MAX_BAD usage readings in a row failed, so the usage is unknown. Treat it as the limit: \
stop the workers, commit what passes, write the handoff, then \`release\`, and tell the owner."
    else
      load
      check_mine
    fi
    sleep "$TICK"
  done
}

# Sets offer to the exit code that fits a turn that may be taken; fails while the other one has it.
may_take() {
  load
  [[ $holder != "$me" ]] ||
    finish 6 "THIS ACCOUNT HOLDS THE TURN, there is nothing to wait for. Run \`take\` to go on working, or \`release\`."
  offer=0
  [[ -n $holder ]] || return 0
  offer=20
  (($(age "$seen") >= STALE))
}

cmd_wait() {
  local offer last_reading=0
  find_session
  while :; do
    check_session
    if may_take && (($(age "$last_reading") >= LIMIT_PAUSE)); then
      last_reading=$(now)
      if read_usage; then
        if at_limit; then
          echo "the turn could be taken, but this account is at its limit: $reached"
        elif may_take; then
          ((offer == 0)) ||
            finish "$offer" "TURN STALE: $holder gave no sign of life since $(at "$seen"). Look at git status, git log and \
git worktree list, then run \`take --after-crash\`."
          finish 0 "TURN FREE: run \`take\`, then read the handoff, the backlog and git log again."
        fi
      fi
    fi
    sleep "$TICK"
  done
}

set_limits() {
  local limit
  [[ $# -eq 2 ]] || bad_usage "two limits are needed, LIMIT5H and LIMITWEEK"
  for limit in "$@"; do
    [[ $limit =~ ^([1-9][0-9]?|100)$ ]] || bad_usage "a limit is an integer from 1 to 100"
  done
  limit5=$1 limitweek=$2
}

[[ $# -ge 1 ]] || bad_usage "a command is needed"
command=$1
shift
case $command in
  help | -h | --help) usage; exit 0 ;;
  init | status) [[ $# -eq 0 ]] || bad_usage "$command takes no argument" ;;
  take) [[ $# -eq 0 || ($# -eq 1 && $1 == --after-crash) ]] || bad_usage "take knows only --after-crash" ;;
  release) [[ $# -eq 1 ]] || bad_usage "release needs one argument, the note in quotes" ;;
  hold | wait) set_limits "$@" ;;
  *) bad_usage "unknown command" ;;
esac

for tool in jq flock git; do
  command -v "$tool" >/dev/null || die 1 "$tool is needed"
done
common=$(git rev-parse --path-format=absolute --git-common-dir) || die 1 "run it inside the checkout"
dir=$common/manager turn=$common/manager/turn.json
me=$(basename -- "${CLAUDE_CONFIG_DIR:-.claude}")
[[ $me != *[[:cntrl:]]* && $me != / ]] || die 1 "CLAUDE_CONFIG_DIR has no usable base name"

case $command in
  init) cmd_init ;;
  status) cmd_status ;;
  take) cmd_take "${1:-}" ;;
  release) cmd_release "$1" ;;
  hold) cmd_hold ;;
  wait) cmd_wait ;;
esac
