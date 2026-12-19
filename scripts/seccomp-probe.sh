#!/bin/bash
# SPDX-License-Identifier: GPL-2.0-only
# Build tools/seccomp-probe/probe.c and run it on the device as the shell user.
# This is the baseline only: an app has a stricter filter, see seccomp-probe-app.sh.
# adb: $ADB or the one on PATH, with the server adb finds (docs/android-build.md).
# usage: [ADB=adb] [ANDROID_SERIAL=...] scripts/seccomp-probe.sh
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
[ $# -eq 0 ] || { echo "usage: [ADB=adb] [ANDROID_SERIAL=...] scripts/seccomp-probe.sh" >&2; exit 2; }
# shellcheck source=scripts/android-env.sh
. "$ROOT/scripts/android-env.sh"

need_adb
OUT=$ABFS/build/seccomp-probe
REMOTE=/data/local/tmp/abfs-probe
mkdir -p "$OUT"

"$CC_aarch64_linux_android" -O2 -Wall -Wextra -Werror \
  -o "$OUT/probe" "$ROOT/tools/seccomp-probe/probe.c"

trap '"$ADB" shell rm -f "$REMOTE"' EXIT
"$ADB" push "$OUT/probe" "$REMOTE" >/dev/null
"$ADB" shell "chmod 755 $REMOTE && $REMOTE /data/local/tmp"
