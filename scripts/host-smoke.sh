#!/bin/bash
# SPDX-License-Identifier: GPL-2.0-only
# Host smoke test (roadmap goal 2): make the test image (scripts/make-test-image.sh), read it
# through the engine read-only from a block source (tools/host-smoke, tools/block-source's
# FileSource) and compare what was read with the manifest; check that the image is unchanged and
# that the engine opening it by its path reads the same; run tools/fs-read's tests on the image,
# and the app's (tools/app/rust) on it and the encrypted one; make the source gone mid-walk, which
# must give an error, not a crash; then feed hostile copies of it to the engine, which must
# give an error or the right tree, never a crash or a hang, and hostile trees (a huge file, a
# directory cycle), which must give an error. Every image is also read as a USB stick of 512- and
# 4096-byte blocks (plan-goal5 S3: tools/usb-sim's simulated device, SCSI over Bulk-Only Transport,
# the commands on the read-only allow-list); the stick gone mid-walk, a clean error; a walk through
# faults it recovers from, the same tree. Copies with one bit flipped in a btree node, or a node
# that cannot be read, which must not be read wrong without that known; damaged files rescued, zeroes
# only for what is lost. Disks without bcachefs, which the app must name. Exits non-zero on any failure.
# Log: $ABFS/logs/host-smoke.log (ABFS defaults to /var/tmp/abfs), or $LOG.
# usage: scripts/host-smoke.sh [--expect MANIFEST] [--damage-short] [--damage-jobs N]
#        (--expect: compare against MANIFEST instead of the image's own, to show that a mismatch
#        fails; --damage-short: of the damage test only a set that takes seconds; --damage-jobs: how
#        many of its parts run at a time, default 4)
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
# shellcheck source=scripts/lib.sh
. "$ROOT/scripts/lib.sh"
OUT=$ABFS/images/smoke
LOG=${LOG:-$ABFS/logs/host-smoke.log}
TIMEOUT_S=300
EXPECT=

# What the damage test is told: all its parts, unless --damage-short is given.
DAMAGE_ARGS=()

USAGE="usage: scripts/host-smoke.sh [--expect MANIFEST] [--damage-short] [--damage-jobs N]"
while [[ $# -gt 0 ]]; do
  case $1 in
    --expect)
      [[ $# -ge 2 ]] || { echo "host-smoke: --expect needs a MANIFEST; $USAGE" >&2; exit 2; }
      EXPECT=$(realpath "$2")
      shift 2 ;;
    --damage-short)
      DAMAGE_ARGS+=(--short)
      shift ;;
    --damage-jobs)
      [[ "${2-}" =~ ^[1-9][0-9]*$ ]] || { echo "host-smoke: --damage-jobs needs a number; $USAGE" >&2; exit 2; }
      DAMAGE_ARGS+=(--jobs "$2")
      shift 2 ;;
    *)
      echo "host-smoke: unexpected argument $1; $USAGE" >&2
      exit 2 ;;
  esac
done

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
  if [[ "$status" -eq 1 ]] && grep -qE -- "$pattern" <<< "$said"; then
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
  [[ "$before" = "$(cat "$img.sha256")" ]] || problem "$name: image changed between making and reading it"
  rm -rf "$dir"
  mkdir -p "$dir"
  status=$(run_engine "$img" "$dir" "$@")
  tail -n 20 "$dir/stderr" | sed "s/^/  $name stderr: /"
  # A write, discard or flush bio that reached a source is refused, and said (os/linux_user/blkdev.rs).
  if grep -q "read-only source:" "$dir/stderr"; then
    problem "$name: the engine sent a source a bio that is not a read: $(grep -m 1 "read-only source:" "$dir/stderr")"
  fi
  if [[ "$status" -ne 0 ]]; then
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
  if [[ "$before" = "$after" ]]; then
    echo "host-smoke: $name: ok: image unchanged, sha256 $after"
  else
    problem "$name: image changed: sha256 $before before, $after after"
  fi
}

# The opcodes the read-only allow-list holds (plan-goal5 2.2): TEST UNIT READY, REQUEST SENSE,
# INQUIRY, READ CAPACITY(10), READ(10), READ(16), SERVICE ACTION IN(16) (READ CAPACITY(16)).
USB_ALLOWED="0x00 0x03 0x12 0x25 0x28 0x88 0x9e"
# check_usb NAME DIR: the summary of what the simulated stick saw (the harness's `# usb:` line in
# DIR/listing) names only allow-listed opcodes and no refused command; sets usb_line to it.
check_usb() {
  local name=$1 op ops bad=
  usb_line=$(grep -m 1 '^# usb: ' "$2/listing" || true)
  if [[ -z "$usb_line" ]]; then
    problem "$name: no '# usb:' summary in $2/listing"
    return
  fi
  read -ra ops <<< "$(sed -n 's/.* opcodes \([0-9a-fx ]*\), .*/\1/p' <<< "$usb_line")"
  for op in "${ops[@]}"; do
    grep -qw -- "$op" <<< "$USB_ALLOWED" || bad="$bad $op"
  done
  if [[ -n "$bad" ]] || ! grep -q ', refused 0,' <<< "$usb_line"; then
    problem "$name: a command off the allow-list ($bad) or refused: $usb_line"
  else
    echo "host-smoke: $name: ok: commands within the allow-list: ${usb_line#\# usb: }"
  fi
}
# check_read_usb NAME IMAGE EXPECT DIR [HARNESS_OPTION...]: check_read through a USB stick of
# 512- and of 4096-byte blocks, into DIR-512 and DIR-4096, and check_usb on each.
check_read_usb() {
  local name=$1 img=$2 expect=$3 dir=$4 bs
  shift 4
  for bs in 512 4096; do
    check_read "$name-usb-$bs" "$img" "$expect" "$dir-$bs" --usb "$bs" "$@"
    check_usb "$name-usb-$bs" "$dir-$bs"
  done
}

# The image, read through the engine from a FileSource.
check_read smoke "$IMG" "$EXPECT" "$OUT/read"
sed 's/^/  engine: /' "$OUT/read/listing"

# tools/fs-read's random access (stat, read_dir, read_at at any offset, read_link, label, UUID) on
# the image through a FileSource and a USB stick of 512- and 4096-byte blocks, against the tree it
# was made from: its tests that need the image (tools/fs-read/tests/image.rs).
FS_READ_LOG=$OUT/fs-read.log
if (cd "$ROOT/tools" && ABFS_FS_READ_IMAGES=$OUT RUSTC_BOOTSTRAP=$ENGINE_RUSTC_BOOTSTRAP \
    cargo test --locked --release --quiet -p abfs-fs-read --test image -- --ignored) \
    > "$FS_READ_LOG" 2>&1 && grep -q '^image: passed$' "$FS_READ_LOG"; then
  grep '^image: .*: ok: ' "$FS_READ_LOG" | sed 's/^image: /host-smoke: fs-read: /'
else
  tail -n 20 "$FS_READ_LOG" | sed 's/^/  fs-read: /'
  problem "fs-read: the Volume tests on $IMG failed (log $FS_READ_LOG)"
fi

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
if [[ "$status" -ne 0 ]] || [[ -z "$reads" ]] || [[ "$reads" -lt 2 ]]; then
  problem "fault: counting the walk's reads: exit $status, reads '${reads:-none}'"
else
  status=$(run_engine "$IMG" "$FAULT/gone" --gone-after $((reads / 2)))
  said=$(grep -v '^\s*$' "$FAULT/gone/stderr" | tail -n 1 || true)
  if [[ "$status" -eq 1 ]] && grep -q "^# source reads: [0-9]*, gone$" "$FAULT/gone/listing"; then
    echo "host-smoke: fault: ok: gone after $((reads / 2)) of $reads reads: clean error: $said"
  else
    problem "fault: gone after $((reads / 2)) of $reads reads: exit $status (expected 1, gone): $said"
  fi
  if grep -q "read-only source:" "$FAULT/gone/stderr"; then
    problem "fault: the engine sent the source a bio that is not a read: $(grep -m 1 "read-only source:" "$FAULT/gone/stderr")"
  fi
fi

# The image as a USB stick (tools/usb-sim): the same tree at 512 and 4096, the manifest byte for
# byte the one read from the FileSource.
check_read_usb smoke "$IMG" "$EXPECT" "$OUT/read-usb"
for bs in 512 4096; do
  cmp -s "$OUT/read/manifest.rust" "$OUT/read-usb-$bs/manifest.rust" \
    || problem "smoke-usb-$bs: the manifest through USB differs from the manifest by source"
done
# The stick through faults a read recovers from (tools/host-smoke's usb::RECOVER: CSW stalls,
# invalid CSWs, a phase error, a timeout, a unit attention): the same tree, with resets and
# cleared halts in the device's log.
check_read smoke-usb-recover "$IMG" "$EXPECT" "$OUT/read-usb-recover" --usb 512 --usb-recover
check_usb smoke-usb-recover "$OUT/read-usb-recover"
if grep -q ' resets [1-9][0-9]*, clear halts [1-9]' <<< "$usb_line"; then
  echo "host-smoke: smoke-usb-recover: ok: reset recovery and cleared halts in the walk"
else
  problem "smoke-usb-recover: no reset or no cleared halt in the walk: $usb_line"
fi
# The stick unplugged at half the walk's READ commands: a clean error (1), the device gone.
reads=$(sed -n 's/^# usb: [0-9]* commands, \([0-9]*\) reads,.*/\1/p' "$OUT/read-usb-512/listing")
if [[ -z "$reads" ]] || [[ "$reads" -lt 2 ]]; then
  problem "usb-gone: the walk's READ commands: '${reads:-none}'"
else
  rm -rf "$FAULT/usb-gone"
  mkdir -p "$FAULT/usb-gone"
  status=$(run_engine "$IMG" "$FAULT/usb-gone" --usb 512 --usb-gone-after $((reads / 2)))
  said=$(grep -v '^\s*$' "$FAULT/usb-gone/stderr" | tail -n 1 || true)
  if [[ "$status" -eq 1 ]] && grep -q '^# usb: .*, gone$' "$FAULT/usb-gone/listing"; then
    echo "host-smoke: usb-gone: ok: unplugged at READ $((reads / 2)) of $reads: clean error: $said"
  else
    problem "usb-gone: unplugged at READ $((reads / 2)) of $reads: exit $status (expected 1, gone): $said"
  fi
  if grep -q "read-only source:" "$FAULT/usb-gone/stderr"; then
    problem "usb-gone: the engine sent the source a bio that is not a read: $(grep -m 1 "read-only source:" "$FAULT/usb-gone/stderr")"
  fi
fi

# The other kinds of image (scripts/make-test-image.sh), each read the same way, from a
# FileSource and as a USB stick.
# kind KIND [HARNESS_OPTION...]: make the image of KIND and check its reads.
kind() {
  local kind=$1 dir=$ABFS/images/$1
  shift
  "$ROOT/scripts/make-test-image.sh" --kind "$kind" "$dir" | tail -n 1
  check_read "$kind" "$dir/$kind.img" "$dir/$kind.manifest" "$dir/read" "$@"
  check_read_usb "$kind" "$dir/$kind.img" "$dir/$kind.manifest" "$dir/read-usb" "$@"
}
# count_listed NAME PATTERN LIST_ARGUMENT...: sets listed to the number of lines of `bcachefs list
# LIST_ARGUMENT...` that match PATTERN. A failing list is the failure, with its stderr; returns 1.
count_listed() {
  local name=$1 pattern=$2 out=$ABFS/images/$1/list status=0
  shift 2
  "$BCACHEFS" list "$@" > "$out" 2> "$out.stderr" || status=$?
  if [[ "$status" -ne 0 ]]; then
    tail -n 20 "$out.stderr" | sed "s/^/  $name list stderr: /"
    problem "$name: bcachefs list $*: exit $status"
    return 1
  fi
  listed=$(grep -c -- "$pattern" "$out" || true)
}
# zstd: some extents must be compressed (bcachefs list shows them), so the read decompresses.
kind compressed
if count_listed compressed 'compress zstd' -b extents "$ABFS/images/compressed/compressed.img"; then
  if [[ "$listed" -gt 0 ]]; then
    echo "host-smoke: compressed: ok: $listed extents compressed with zstd"
  else
    problem "compressed: no extent is compressed with zstd"
  fi
fi
# 10 000 entries in one directory: its dirents must fill more than one btree node.
kind many
if count_listed many 'type btree_ptr_v2' -b dirents -m nodes "$ABFS/images/many/many.img"; then
  if [[ "$listed" -gt 1 ]]; then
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
# Refused by tools/fs-read before the engine's open, which would ask the keyring, then a prompt.
expect_refusal no-passphrase "no passphrase was given: no_encryption_key" "$ENC/encrypted.img" \
  "$ENC/read-none"
# The tree the owner puts on the test stick (docs/usb-stick.md): its image read the same way.
kind usb-stick
# Symlinks to directories and symlinks to leave out: the walk lists each as a symlink.
kind links

# The app's calls (tools/app/rust, plan-goal5 S7) on the smoke image through a FileSource and a
# USB stick of 512- and 4096-byte blocks: roots, documents and children in their projection,
# every file read through open and read, the symlink shown as its target, a write mode refused,
# an unplugged stick gone, the image closed and opened again (an old handle gone, the same id read
# anew), the encrypted image as a locked root, its copy with the key in the clear opened and
# read, and the links image's symlinks to directories as their targets
# (tools/app/rust/tests/image.rs).
APP_LOG=$ABFS/images/app.log
if (cd "$ROOT/tools" && ABFS_APP_IMAGES=$ABFS/images RUSTC_BOOTSTRAP=$ENGINE_RUSTC_BOOTSTRAP \
    cargo test --locked --release --quiet -p abfs-app --test image -- --ignored --nocapture) \
    > "$APP_LOG" 2>&1 && grep -q '^image: passed$' "$APP_LOG"; then
  grep '^image: .*: ok' "$APP_LOG" | sed 's/^image: /host-smoke: app: /'
else
  tail -n 20 "$APP_LOG" | sed 's/^/  app: /'
  problem "app: the provider's calls on the images failed (log $APP_LOG)"
fi

# Why a read failed (tools/app/rust/tests/errors.rs): wrong bytes, a bad sector, a stick that is gone
# and any other failure are told apart, on plain and compressed files, and on compressed ones without
# checksums, whose wrong bytes only the decompression notices; no wrong byte is given out.
"$ROOT/scripts/make-test-image.sh" --kind nochecksum "$ABFS/images/nochecksum" | tail -n 1
ERRORS_LOG=$ABFS/images/errors.log
if (cd "$ROOT/tools" && ABFS_APP_IMAGES=$ABFS/images RUSTC_BOOTSTRAP=$ENGINE_RUSTC_BOOTSTRAP \
    cargo test --locked --release --quiet -p abfs-app --test errors -- --ignored --nocapture) \
    > "$ERRORS_LOG" 2>&1 && grep -qa '^errors: passed$' "$ERRORS_LOG"; then
  grep -aE '^errors: [^:]*: ok: ' "$ERRORS_LOG" | sed 's/^errors: /host-smoke: errors: /'
else
  tail -n 20 "$ERRORS_LOG" | sed 's/^/  errors: /'
  problem "errors: a failed read said the wrong cause, or gave out wrong bytes (log $ERRORS_LOG)"
fi

# The report (tools/app/rust/tests/report.rs, plan-goal6 S3) of the smoke image while data of a file
# arrives damaged, once the stick is gone and once it is closed: the state, the count and the log, and no
# name of a file.
REPORT_LOG=$ABFS/images/report.log
if (cd "$ROOT/tools" && ABFS_APP_IMAGES=$ABFS/images RUSTC_BOOTSTRAP=$ENGINE_RUSTC_BOOTSTRAP \
    cargo test --locked --release --quiet -p abfs-app --test report -- --ignored --nocapture) \
    > "$REPORT_LOG" 2>&1 && grep -qa '^report: passed$' "$REPORT_LOG"; then
  grep -aE '^report: [^:]*: ok' "$REPORT_LOG" | sed 's/^report: /host-smoke: report: /'
else
  tail -n 20 "$REPORT_LOG" | sed 's/^/  report: /'
  problem "report: the report of a damaged disk is wrong (log $REPORT_LOG)"
fi

# The rescue read of damaged files (plan-damage D6, tools/app/rust/tests/rescue.rs): the bytes that can be
# had, zeroes for no more than what is lost, and an error for a device that is gone.
RESCUE_LOG=$ABFS/images/rescue.log
if (cd "$ROOT/tools" && ABFS_APP_IMAGES=$ABFS/images RUSTC_BOOTSTRAP=$ENGINE_RUSTC_BOOTSTRAP \
    cargo test --locked --release --quiet -p abfs-app --test rescue -- --ignored) \
    > "$RESCUE_LOG" 2>&1 && grep -qa '^rescue: passed$' "$RESCUE_LOG"; then
  grep -aE '^rescue: [^:]*: ok: ' "$RESCUE_LOG" | sed 's/^rescue: /host-smoke: rescue: /'
else
  tail -n 20 "$RESCUE_LOG" | sed 's/^/  rescue: /'
  problem "rescue: a damaged file rescued wrong, or a failure taken for damage (log $RESCUE_LOG)"
fi

# The close of a volume looks once more for signs of damage (plan-damage D4, tools/fs-read/src/tests.rs).
CLOSE_LOG=$ABFS/images/close.log
if (cd "$ROOT/tools" && ABFS_APP_IMAGES=$ABFS/images RUSTC_BOOTSTRAP=$ENGINE_RUSTC_BOOTSTRAP \
    cargo test --locked --release -p abfs-fs-read --lib -- --ignored --exact \
    tests::damage_nobody_saw_before_the_close_is_told_by_it) \
    > "$CLOSE_LOG" 2>&1 && grep -qa '^test result: ok. 1 passed' "$CLOSE_LOG"; then
  echo "host-smoke: close: ok: damage met since the last call is told by the close"
else
  tail -n 20 "$CLOSE_LOG" | sed 's/^/  close: /'
  problem "close: damage met since the last call is not told (log $CLOSE_LOG)"
fi

# Damaged and unreadable btree nodes (gap G38): the undamaged images show nothing; one flipped bit
# in a dirents, inodes or extents node never gives a wrong name or byte without the damage known
# when it is given, nor does such a node that cannot be read without that known, and a sound disk is
# not called damaged (tools/app/rust/tests/damage.rs). Timeouts are counted. With the
# checksum made again an answer may be wrong and silent only within a named limit, each printed;
# every case is a line in the log. The test has named parts, four at a time (--damage-jobs N); how many
# are through is compared with how many there are. --damage-short runs a set of them only, and says so.
"$ROOT/scripts/make-test-image.sh" --kind unclean "$ABFS/images/unclean" | tail -n 1
DAMAGE_LOG=$ABFS/images/damage.log
# Whether the log says that each part asked is through, and, unless the short set was asked, that this is all.
damage_whole() {
  local line pattern='^damage: parts: ([0-9]+) of ([0-9]+) asked are through, of ([0-9]+) in all'
  line=$(grep -aE "$pattern" "$DAMAGE_LOG") || return 1
  [[ "$line" =~ $pattern && "${BASH_REMATCH[1]}" -eq "${BASH_REMATCH[2]}" ]] || return 1
  if [[ " ${DAMAGE_ARGS[*]} " == *" --short "* ]]; then
    grep -qa '^damage: passed, but only ' "$DAMAGE_LOG"
  else
    [[ "${BASH_REMATCH[1]}" -eq "${BASH_REMATCH[3]}" ]] && grep -qa '^damage: passed$' "$DAMAGE_LOG"
  fi
}
if (cd "$ROOT/tools" && ABFS_APP_IMAGES=$ABFS/images RUSTC_BOOTSTRAP=$ENGINE_RUSTC_BOOTSTRAP \
    cargo test --locked --release --quiet -p abfs-app --test damage -- --ignored "${DAMAGE_ARGS[@]}") \
    > "$DAMAGE_LOG" 2>&1 && damage_whole; then
  grep -aE '^damage: [^:]*: (ok|counted): |^damage: (parts: |passed)' "$DAMAGE_LOG" | sed 's/^damage: /host-smoke: damage: /'
else
  grep -aE '^damage: [^:]*: counted: |^damage: FAIL|SILENT|SOUND, CALLED|CRASH|^damage: part [^:]*: FAILED' "$DAMAGE_LOG" | sed 's/^/  /' || true
  tail -n 20 "$DAMAGE_LOG" | sed 's/^/  damage: /'
  problem "damage: a damaged image read without a word, or a crash (log $DAMAGE_LOG)"
fi

# What the app says of a disk (tools/app/rust/tests/state.rs, plan-goal6 S1), on the images above and
# on three made here: one that asks for a recovery pass, one with the option errors=panic, both copies
# of the smoke image, and one only formatted.
STATE=$ABFS/images/state
rm -rf "$STATE"
mkdir -p "$STATE"
cp --sparse=always "$ABFS/images/smoke/smoke.img" "$STATE/check-due.img"
cp --sparse=always "$ABFS/images/smoke/smoke.img" "$STATE/errors-panic.img"
truncate -s 64M "$STATE/only-formatted.img"
STATE_LOG=$STATE/state.log
if ( "$BCACHEFS" recovery-pass --set check_extents "$STATE/check-due.img" &&
    "$BCACHEFS" set-fs-option --errors=panic "$STATE/errors-panic.img" &&
    "$BCACHEFS" format --quiet "$STATE/only-formatted.img" &&
    cd "$ROOT/tools" && ABFS_APP_IMAGES=$ABFS/images RUSTC_BOOTSTRAP=$ENGINE_RUSTC_BOOTSTRAP \
    cargo test --locked --release --quiet -p abfs-app --test state -- --ignored --nocapture ) \
    > "$STATE_LOG" 2>&1 && grep -qa '^state: passed$' "$STATE_LOG"; then
  grep -aE '^state: [^:]*: ok' "$STATE_LOG" | sed 's/^state: /host-smoke: state: /'
else
  tail -n 20 "$STATE_LOG" | sed 's/^/  state: /'
  problem "state: the app said the wrong state of a disk (log $STATE_LOG)"
fi

# What the app says of a disk without bcachefs (tools/app/rust/tests/foreign.rs, plan-goal6 S2): disks the
# test makes in memory, also as USB sticks of 512- and 4096-byte blocks, are named; a failed read is told as
# that; and the smoke image with the marks of others in front opens as before.
FOREIGN_LOG=$ABFS/images/foreign.log
if (cd "$ROOT/tools" && ABFS_APP_IMAGES=$ABFS/images RUSTC_BOOTSTRAP=$ENGINE_RUSTC_BOOTSTRAP \
    cargo test --locked --release -p abfs-app --test foreign -- --include-ignored --nocapture) \
    > "$FOREIGN_LOG" 2>&1 && grep -qa '^test result: ok. 2 passed' "$FOREIGN_LOG"; then
  grep -aoE 'foreign: [^:]*: ok.*' "$FOREIGN_LOG" | sed 's/^/host-smoke: /'
else
  tail -n 20 "$FOREIGN_LOG" | sed 's/^/  foreign: /'
  problem "foreign: a disk without bcachefs was not named, or one with it was (log $FOREIGN_LOG)"
fi

# Hostile copies. Each must end in an error exit (1) or in the right tree; a signal, a panic
# (101) or the timeout (124) is a failure.
SB_OFFSET=4096
SB_BYTES=4096
hostile() {
  local name=$1 dir=$OUT/hostile/$1 status sum
  sum=$(sha256sum "$dir/image" | cut -d' ' -f1)
  status=$(run_engine "$dir/image" "$dir")
  [[ "$sum" = "$(sha256sum "$dir/image" | cut -d' ' -f1)" ]] || problem "$name: the engine changed the copy"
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
# DEFAULT_MAX_BYTES, 64 GiB): proof of no abort and no hang, with a named error. A filesystem
# that caps a file's size (ext4: 16 TiB, the hosted runner's) gets the largest of the sizes
# below it takes, all over the budget; none taken skips the case, saying why.
mkdir -p "$OUT/hostile/huge-file/source"
echo small > "$OUT/hostile/huge-file/source/small.txt"
huge_size=
for size in 1P 8T 1T; do
  if truncate -s "$size" "$OUT/hostile/huge-file/source/huge-sparse" 2> "$OUT/hostile/huge-file/truncate.err"; then
    huge_size=$size
    break
  fi
  echo "host-smoke: huge-file: a sparse file of $size refused: $(cat "$OUT/hostile/huge-file/truncate.err")"
done
if [[ -n "$huge_size" ]]; then
  echo "host-smoke: huge-file: a sparse file of $huge_size"
  make_image huge-file
  expect_error huge-file "huge-sparse: size [0-9]+ is over the harness's byte budget"
else
  echo "host-smoke: SKIP: huge-file: this filesystem takes no sparse file of 1P, 8T or 1T"
fi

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

if [[ "$fail" -ne 0 ]]; then
  echo "host-smoke: FAILED (log $LOG)"
  exit 1
fi
echo "host-smoke: passed (log $LOG)"
