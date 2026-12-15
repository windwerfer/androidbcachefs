#!/bin/bash
# SPDX-License-Identifier: GPL-2.0
# Host smoke test (roadmap goal 2): make the test image (scripts/make-test-image.sh), read it
# through the engine read-only (tools/host-smoke) and compare what was read with the manifest;
# check that the image is unchanged; then feed hostile copies of it to the engine, which must
# give an error or the right tree, never a crash or a hang. Exits non-zero on any failure.
# Log: /var/tmp/abfs/logs/host-smoke.log.
# usage: scripts/host-smoke.sh [--expect MANIFEST]   (compare against MANIFEST instead of the
#        image's own; for showing that a mismatch fails)
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
OUT=/var/tmp/abfs/images/smoke
LOG=/var/tmp/abfs/logs/host-smoke.log
TIMEOUT_S=300
EXPECT=

case "${1-}" in
  --expect) EXPECT=$(realpath "$2") ;;
  "") ;;
  *) echo "usage: scripts/host-smoke.sh [--expect MANIFEST]" >&2; exit 2 ;;
esac

mkdir -p "$(dirname "$LOG")"
exec > >(tee "$LOG") 2>&1
echo "host-smoke: $(date -u +%FT%TZ), $(git -C "$ROOT" rev-parse --short HEAD)"

"$ROOT/scripts/make-test-image.sh" "$OUT"
IMG=$OUT/smoke.img
EXPECT=${EXPECT:-$OUT/smoke.manifest}

export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-/var/tmp/abfs/target}
# As bcachefs-tools/.cargo/config.toml, which a build of tools/host-smoke does not read: the
# engine's crates use unstable features, allowed for those crates alone, by name.
(cd "$ROOT/tools/host-smoke" &&
  RUSTC_BOOTSTRAP=bcachefs_kernel,bcachefs_errno,bcachefs_vstructs cargo build --locked --release --quiet)
SMOKE=$CARGO_TARGET_DIR/release/abfs-host-smoke

fail=0
problem() { echo "host-smoke: FAIL: $*"; fail=1; }

# run_engine IMAGE DIR: the harness on IMAGE, its tree copied to DIR/tree; prints its exit status.
run_engine() {
  local status=0
  timeout "$TIMEOUT_S" "$SMOKE" "$1" "$2/tree" > "$2/listing" 2> "$2/stderr" || status=$?
  echo "$status"
}

# The image, read through the engine.
before=$(sha256sum "$IMG" | cut -d' ' -f1)
[ "$before" = "$(cat "$OUT/smoke.img.sha256")" ] || problem "image changed between making and reading it"
mkdir -p "$OUT/read"
status=$(run_engine "$IMG" "$OUT/read")
sed 's/^/  engine: /' "$OUT/read/listing"
tail -n 20 "$OUT/read/stderr" | sed 's/^/  stderr: /'
if [ "$status" -ne 0 ]; then
  problem "reading $IMG: exit $status"
else
  python3 -I "$ROOT/scripts/tree-manifest.py" "$OUT/read/tree" > "$OUT/read/manifest"
  if diff -u "$EXPECT" "$OUT/read/manifest" > "$OUT/read/manifest.diff"; then
    echo "host-smoke: ok: $(wc -l < "$EXPECT") entries read through the engine match $EXPECT"
  else
    sed 's/^/  diff: /' "$OUT/read/manifest.diff"
    problem "what the engine read differs from $EXPECT"
  fi
fi
after=$(sha256sum "$IMG" | cut -d' ' -f1)
if [ "$before" = "$after" ]; then
  echo "host-smoke: ok: image unchanged, sha256 $after"
else
  problem "image changed: sha256 $before before, $after after"
fi

# Hostile copies. Each must end in an error exit (1) or in the right tree; a signal, a panic
# (101) or the timeout (124) is a failure.
SB_OFFSET=4096
SB_BYTES=4096
hostile() {
  local name=$1 dir=$OUT/hostile/$1 status sum
  sum=$(sha256sum "$dir/image" | cut -d' ' -f1)
  status=$(run_engine "$dir/image" "$dir")
  [ "$sum" = "$(sha256sum "$dir/image" | cut -d' ' -f1)" ] || problem "$name: the engine changed the copy"
  local said
  said=$(grep -v '^\s*$' "$dir/stderr" | tail -n 1 || true)
  case "$status" in
    0)
      python3 -I "$ROOT/scripts/tree-manifest.py" "$dir/tree" > "$dir/manifest"
      if diff -q "$OUT/smoke.manifest" "$dir/manifest" > /dev/null; then
        echo "host-smoke: ok: $name: read, and the tree is right"
      else
        problem "$name: exit 0 with a wrong tree"
      fi ;;
    1) echo "host-smoke: ok: $name: clean error: $said" ;;
    *) problem "$name: exit $status (124 timeout, 101 panic, >128 signal): $said" ;;
  esac
}
rm -rf "$OUT/hostile"
mkdir -p "$OUT/hostile/truncated-1m" "$OUT/hostile/truncated-half" "$OUT/hostile/garbage-sb"
head -c $((1 << 20)) "$IMG" > "$OUT/hostile/truncated-1m/image"
head -c $(($(stat -c %s "$IMG") / 2)) "$IMG" > "$OUT/hostile/truncated-half/image"
cp "$IMG" "$OUT/hostile/garbage-sb/image"
python3 -I - "$OUT/hostile/garbage-sb/image" "$SB_OFFSET" "$SB_BYTES" <<'EOF'
import hashlib, sys
path, offset, n = sys.argv[1], int(sys.argv[2]), int(sys.argv[3])
with open(path, "r+b") as f:
    f.seek(offset)
    f.write(hashlib.shake_256(b"androidbcachefs garbage-sb").digest(n))
EOF
for h in truncated-1m truncated-half garbage-sb; do hostile "$h"; done

if [ "$fail" -ne 0 ]; then
  echo "host-smoke: FAILED (log $LOG)"
  exit 1
fi
echo "host-smoke: passed (log $LOG)"
