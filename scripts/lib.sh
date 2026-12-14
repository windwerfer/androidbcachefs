# shellcheck shell=bash
# SPDX-License-Identifier: GPL-2.0
# Helpers the scripts share; sourced after ROOT is set.

# upstream_field sha|url: that field of the pin in UPSTREAM; fails when it is missing.
upstream_field() {
  local value
  value=$(sed -n "s/^$1=//p" "$ROOT/UPSTREAM")
  [ -n "$value" ] || { echo "$(basename "$0"): UPSTREAM needs $1=" >&2; return 1; }
  printf '%s\n' "$value"
}

# The clone's commits carry the identity of this repository.
export_identity() {
  local name email
  name=$(git -C "$ROOT" config user.name)
  email=$(git -C "$ROOT" config user.email)
  export GIT_COMMITTER_NAME=${GIT_COMMITTER_NAME:-$name} GIT_COMMITTER_EMAIL=${GIT_COMMITTER_EMAIL:-$email}
  export GIT_AUTHOR_NAME=${GIT_AUTHOR_NAME:-$name} GIT_AUTHOR_EMAIL=${GIT_AUTHOR_EMAIL:-$email}
}

# format_series SHA [format-patch options]: the clone's commits above SHA. The output
# depends on their content only, so it can be compared with patches/.
format_series() {
  local sha=$1
  shift
  git -C "$ROOT/bcachefs-tools" format-patch -q --no-signature --zero-commit --full-index -N "$@" "$sha..HEAD"
}
