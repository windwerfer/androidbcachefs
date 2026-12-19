#!/bin/bash
# SPDX-License-Identifier: GPL-2.0-only
# Host smoke test (roadmap goal 2): make the test image (scripts/make-test-image.sh), read it
# through the engine read-only from a block source (tools/host-smoke, tools/block-source's
# FileSource) and compare what was read with the manifest; check that the image is unchanged and
# that the engine opening it by its path reads the same; make the source gone mid-walk, which
# must give an error, not a crash; then feed hostile copies of it to the engine, which must
# give an error or the right tree, never a crash or a hang, and hostile trees (a huge file, a
# directory cycle), which must give an error. Exits non-zero on any failure.
# Log: $ABFS/logs/host-smoke.log (ABFS defaults to /var/tmp/abfs), or $LOG.
# usage: scripts/host-smoke.sh [--expect MANIFEST]   (compare against MANIFEST instead of the
#        image's own; for showing that a mismatch fails)
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
# shellcheck source=scripts/lib.sh
. "$ROOT/scripts/lib.sh"
OUT=$ABFS/images/smoke
LOG=${LOG:-$ABFS/logs/host-smoke.log}
TIMEOUT_S=300
EXPECT=

USAGE="usage: scripts/host-smoke.sh [--expect MANIFEST]"
if [ "${1-}" = --expect ]; then
  [ $# -ge 2 ] || { echo "host-smoke: --expect needs a MANIFEST; $USAGE" >&2; exit 2; }
  EXPECT=$(realpath "$2")
  shift 2
fi
[ $# -eq 0 ] || { echo "host-smoke: unexpected argument $1; $USAGE" >&2; exit 2; }

mkdir -p "$(dirname "$LOG")"
exec > >(tee "$LOG") 2>&1
echo "host-smoke: $(date -u +%FT%TZ), $(git -C "$ROOT" rev-parse --short HEAD)"

"$ROOT/scripts/make-test-image.sh" "$OUT"
"$ROOT/scripts/tools-sync.sh"
print_toolchain host-smoke "$ROOT/bcachefs-tools"
print_toolchain host-smoke "$ROOT/tools"
IMG=$OUT/smoke.img
EXPECT=${EXPECT:-$OUT/smoke.manifest}

export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-$ABFS/target}
(cd "$ROOT/tools/host-smoke" && RUSTC_BOOTSTRAP=$ENGINE_RUSTC_BOOTSTRAP cargo build --locked --release --quiet)
SMOKE=$CARGO_TARGET_DIR/release/abfs-host-smoke
BCACHEFS=$CARGO_TARGET_DIR/release/bcachefs

fail=0
problem() { echo "host-smoke: FAIL: $*"; fail=1; }

# run_engine IMAGE DIR [HARNESS_OPTION...]: the harness on IMAGE, its tree copied to DIR/tree and
# its own manifest in DIR/manifest.rust; prints its exit status. No stdin: nothing may prompt.
run_engine() {
  local status=0
  timeout "$TIMEOUT_S" "$SMOKE" "${@:3}" --manifest "$2/manifest.rust" "$1" "$2/tree" \
    < /dev/null > "$2/listing" 2> "$2/stderr" || status=$?
  echo "$status"
}

# expect_refusal NAME PATTERN IMAGE DIR [HARNESS_OPTION...]: the harness on IMAGE (output in DIR)
# exits 1, its last stderr line matching PATTERN: an error named, not a crash or a hang.
expect_refusal() {
  local name=$1 pattern=$2 status said
  status=$(run_engine "$3" "$4" "${@:5}")
  said=$(grep -v '^\s*$' "$4/stderr" | tail -n 1 || true)
  if [ "$status" -eq 1 ] && grep -qE -- "$pattern" <<< "$said"; then
    echo "host-smoke: ok: $name: refused: $said"
  else
    problem "$name: exit $status, expected 1 with \"$pattern\": $said"
  fi
}

# check_read NAME IMAGE EXPECT DIR [HARNESS_OPTION...]: IMAGE read through the engine into the new
# DIR; what it read must match the manifest EXPECT, the Rust manifest the Python one, and IMAGE
# must be unchanged.
check_read() {
  local name=$1 img=$2 expect=$3 dir=$4 before after status
  shift 4
  before=$(sha256sum "$img" | cut -d' ' -f1)
  [ "$before" = "$(cat "$img.sha256")" ] || problem "$name: image changed between making and reading it"
  rm -rf "$dir"
  mkdir -p "$dir"
  status=$(run_engine "$img" "$dir" "$@")
  tail -n 20 "$dir/stderr" | sed "s/^/  $name stderr: /"
  # A write, discard or flush bio that reached a source is refused, and said (os/linux_user/blkdev.rs).
  if grep -q "read-only source:" "$dir/stderr"; then
    problem "$name: the engine sent a source a bio that is not a read: $(grep -m 1 "read-only source:" "$dir/stderr")"
  fi
  if [ "$status" -ne 0 ]; then
    problem "$name: reading $img: exit $status"
  else
    python3 -I "$ROOT/scripts/tree-manifest.py" "$dir/tree" > "$dir/manifest"
    compare_manifest "host-smoke: $name" "$expect" "$dir/manifest" || problem "$name: what the engine read differs from $expect"
    # The Rust manifest (tools/smoke-walk, as the Android library writes it) is the Python one.
    if cmp -s "$dir/manifest" "$dir/manifest.rust"; then
      echo "host-smoke: $name: ok: the Rust manifest is the Python manifest, byte for byte"
    else
      diff -u "$dir/manifest" "$dir/manifest.rust" | head -n 20 || true
      problem "$name: the Rust manifest differs from the Python manifest of the copy"
    fi
  fi
  after=$(sha256sum "$img" | cut -d' ' -f1)
  if [ "$before" = "$after" ]; then
    echo "host-smoke: $name: ok: image unchanged, sha256 $after"
  else
    problem "$name: image changed: sha256 $before before, $after after"
  fi
}

# The image, read through the engine from a FileSource.
check_read smoke "$IMG" "$EXPECT" "$OUT/read"
sed 's/^/  engine: /' "$OUT/read/listing"

# The engine opening the image by its path itself (as the Android smoke test still does) reads
# the same tree. A file's logical block differs: FileSource says 512 bytes, the path open the
# file's st_blksize; the options the engine ended with show whether it retried buffered.
check_read smoke-by-path "$IMG" "$EXPECT" "$OUT/read-by-path" --by-path
if cmp -s "$OUT/read/manifest.rust" "$OUT/read-by-path/manifest.rust"; then
  echo "host-smoke: smoke: ok: the manifest by source is the manifest by path, byte for byte"
else
  problem "smoke: the manifest by source differs from the manifest by path"
fi
for d in read read-by-path; do
  echo "host-smoke: $d: engine $(grep -m 1 -o 'with options: .*' "$OUT/$d/stderr" || echo 'with options: (not printed)')"
done

# The source gone mid-walk (tools/host-smoke's fault source): a clean error exit (1), not a panic
# (101), a signal or a hang. The walk's reads are counted first; the source goes at half of them.
FAULT=$OUT/fault
rm -rf "$FAULT"
mkdir -p "$FAULT/count" "$FAULT/gone"
status=$(run_engine "$IMG" "$FAULT/count" --count-reads)
reads=$(sed -n 's/^# source reads: \([0-9]*\)$/\1/p' "$FAULT/count/listing")
if [ "$status" -ne 0 ] || [ -z "$reads" ] || [ "$reads" -lt 2 ]; then
  problem "fault: counting the walk's reads: exit $status, reads '${reads:-none}'"
else
  status=$(run_engine "$IMG" "$FAULT/gone" --gone-after $((reads / 2)))
  said=$(grep -v '^\s*$' "$FAULT/gone/stderr" | tail -n 1 || true)
  if [ "$status" -eq 1 ] && grep -q "^# source reads: [0-9]*, gone$" "$FAULT/gone/listing"; then
    echo "host-smoke: fault: ok: gone after $((reads / 2)) of $reads reads: clean error: $said"
  else
    problem "fault: gone after $((reads / 2)) of $reads reads: exit $status (expected 1, gone): $said"
  fi
  if grep -q "read-only source:" "$FAULT/gone/stderr"; then
    problem "fault: the engine sent the source a bio that is not a read: $(grep -m 1 "read-only source:" "$FAULT/gone/stderr")"
  fi
fi

# The other kinds of image (scripts/make-test-image.sh), each read the same way.
# kind KIND [HARNESS_OPTION...]: make the image of KIND and check its read.
kind() {
  local kind=$1 dir=$ABFS/images/$1
  shift
  "$ROOT/scripts/make-test-image.sh" --kind "$kind" "$dir" | tail -n 1
  check_read "$kind" "$dir/$kind.img" "$dir/$kind.manifest" "$dir/read" "$@"
}
# count_listed NAME PATTERN LIST_ARGUMENT...: sets listed to the number of lines of `bcachefs list
# LIST_ARGUMENT...` that match PATTERN. A failing list is the failure, with its stderr; returns 1.
count_listed() {
  local name=$1 pattern=$2 out=$ABFS/images/$1/list status=0
  shift 2
  "$BCACHEFS" list "$@" > "$out" 2> "$out.stderr" || status=$?
  if [ "$status" -ne 0 ]; then
    tail -n 20 "$out.stderr" | sed "s/^/  $name list stderr: /"
    problem "$name: bcachefs list $*: exit $status"
    return 1
  fi
  listed=$(grep -c -- "$pattern" "$out" || true)
}
# zstd: some extents must be compressed (bcachefs list shows them), so the read decompresses.
kind compressed
if count_listed compressed 'compress zstd' -b extents "$ABFS/images/compressed/compressed.img"; then
  if [ "$listed" -gt 0 ]; then
    echo "host-smoke: compressed: ok: $listed extents compressed with zstd"
  else
    problem "compressed: no extent is compressed with zstd"
  fi
fi
# 10 000 entries in one directory: its dirents must fill more than one btree node.
kind many
if count_listed many 'type btree_ptr_v2' -b dirents -m nodes "$ABFS/images/many/many.img"; then
  if [ "$listed" -gt 1 ]; then
    echo "host-smoke: many: ok: the dirents fill $listed btree nodes"
  else
    problem "many: the dirents fill $listed btree node(s), not more than one"
  fi
fi
# Unlocked by the passphrase's key handed to the engine's open, no keyring. The data is not in
# the image in the clear; a wrong passphrase, or none, is a clean error.
ENC=$ABFS/images/encrypted
kind encrypted --passphrase-file "$ENC/passphrase"
if grep -qaF "Hello from androidbcachefs" "$ENC/encrypted.img"; then
  problem "encrypted: hello.txt's text is in the image in the clear"
else
  echo "host-smoke: encrypted: ok: hello.txt's text is not in the image in the clear"
fi
echo "not the passphrase" > "$ENC/wrong.passphrase"
mkdir -p "$ENC/read-wrong" "$ENC/read-none"
expect_refusal wrong-passphrase incorrect_encryption_key "$ENC/encrypted.img" "$ENC/read-wrong" \
  --passphrase-file "$ENC/wrong.passphrase"
expect_refusal no-passphrase no_encryption_key "$ENC/encrypted.img" "$ENC/read-none"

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

# Hostile trees, each in a small image of its own: the walk must refuse them with the error
# named (exit 1), not abort the process or recurse without end.
# expect_error NAME PATTERN: the harness on hostile/NAME/image exits 1, its last stderr line
# matching PATTERN.
expect_error() {
  expect_refusal "$1" "$2" "$OUT/hostile/$1/image" "$OUT/hostile/$1"
}
# make_image NAME [FORMAT_OPTION...]: hostile/NAME/image from the tree hostile/NAME/source.
make_image() {
  local dir=$OUT/hostile/$1
  shift
  truncate -s "${HOSTILE_IMAGE_MIB}M" "$dir/image"
  "$BCACHEFS" format --quiet "$@" --source="$dir/source" "$dir/image" > /dev/null
}
HOSTILE_IMAGE_MIB=64

# A sparse file of 1 PiB: the walk streams it, so memory is no limit, but reading it would take
# far too long. The harness refuses it up front as over its byte budget (tools/host-smoke,
# DEFAULT_MAX_BYTES, 64 GiB): proof of no abort and no hang, with a named error.
mkdir -p "$OUT/hostile/huge-file/source"
echo small > "$OUT/hostile/huge-file/source/small.txt"
truncate -s 1P "$OUT/hostile/huge-file/source/huge-sparse"
make_image huge-file
expect_error huge-file "huge-sparse: size [0-9]+ is over the harness's byte budget"

# A directory cycle: the dirent of cycle-top/cycle-mid/cycle-back points back at cycle-top. The
# image has no metadata checksums, so the dirent's value can be edited in place: d_inum (le64),
# d_type (DT_DIR, 4), then the name. Every copy of it (btree node and journal) is changed.
mkdir -p "$OUT/hostile/dir-cycle/source/cycle-top/cycle-mid/cycle-back"
make_image dir-cycle --metadata_checksum=none
python3 -I - "$OUT/hostile/dir-cycle/image" <<'EOF'
import sys
DT_DIR = b"\x04"
path = sys.argv[1]
with open(path, "rb") as f:
    img = bytearray(f.read())
def d_inum(name):
    at = img.index(DT_DIR + name + b"\x00")
    return bytes(img[at - 8:at])
top, back = d_inum(b"cycle-top"), d_inum(b"cycle-back")
pattern = back + DT_DIR + b"cycle-back\x00"
at, edits = img.find(pattern), 0
while at >= 0:
    img[at:at + 8] = top
    edits += 1
    at = img.find(pattern, at + 1)
if not edits:
    sys.exit("dir-cycle: dirent of cycle-back not found")
with open(path, "wb") as f:
    f.write(img)
EOF
expect_error dir-cycle "cycle-top/cycle-mid/cycle-back: directory [0-9:]+ met twice"

if [ "$fail" -ne 0 ]; then
  echo "host-smoke: FAILED (log $LOG)"
  exit 1
fi
echo "host-smoke: passed (log $LOG)"
