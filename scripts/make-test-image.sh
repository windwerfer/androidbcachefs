#!/bin/bash
# SPDX-License-Identifier: GPL-2.0
# Make the smoke-test image: a fixed tree, put into a bcachefs image file by the engine's own
# `bcachefs format --source` (no mount, no loop device, no root), its manifest
# (scripts/tree-manifest.py) and its sha256. Unencrypted, default options. Rebuilds from
# scratch on every run. Rules: docs/contracts/test-images.md.
# usage: scripts/make-test-image.sh [OUTDIR]   (default $ABFS/images/smoke; ABFS defaults to /var/tmp/abfs)
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
# shellcheck source=scripts/lib.sh
. "$ROOT/scripts/lib.sh"
OUT=${1:-$ABFS/images/smoke}
IMAGE_MIB=64
UUID=8a3c1e52-6b0d-4c3f-9f1e-0123456789ab
LABEL=abfs-smoke

case "$OUT" in
  "$ABFS"/*|/tmp/*) ;;
  *) echo "make-test-image: OUTDIR must be under $ABFS or /tmp, not $OUT" >&2; exit 1 ;;
esac

"$ROOT/scripts/apply-patches.sh"
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-$ABFS/target}
(cd "$ROOT/bcachefs-tools" && cargo build --locked --release --quiet --bin bcachefs)
BCACHEFS=$CARGO_TARGET_DIR/release/bcachefs

rm -rf "$OUT"
mkdir -p "$OUT/tree"
TREE=$OUT/tree

# The tree. Pseudo-random data is SHAKE-256 of a fixed seed: the same bytes on every host.
python3 -I - "$TREE" <<'EOF'
import hashlib, os, sys
tree = sys.argv[1]
def put(path, data):
    full = os.path.join(tree, path)
    os.makedirs(os.path.dirname(full), exist_ok=True)
    with open(full, "wb") as f:
        f.write(data)
def noise(seed, n):
    return hashlib.shake_256(b"androidbcachefs smoke " + seed.encode()).digest(n)
put("hello.txt", b"Hello from androidbcachefs.\n")
put("empty", b"")
put("random-1m.bin", noise("random-1m", 1 << 20))
put("large-5m.bin", noise("large-5m", (5 << 20) + 123))
put("nested/top.txt", b"one level down\n")
put("nested/level1/mid.txt", b"two levels down\n")
put("nested/level1/level2/deep.txt", b"three levels down\n")
put("nested/level1/level2/odd-4097.bin", noise("odd-4097", 4097))
put("grüße-日本.txt", "Grüße, 日本\n".encode())
os.symlink("hello.txt", os.path.join(tree, "link-to-hello"))
# Every bcachefs has an empty lost+found from format; copying skips the source's.
os.mkdir(os.path.join(tree, "lost+found"))
EOF

truncate -s "${IMAGE_MIB}M" "$OUT/smoke.img"
"$BCACHEFS" format --quiet --uuid="$UUID" --fs_label="$LABEL" --source="$TREE" "$OUT/smoke.img"

python3 -I "$ROOT/scripts/tree-manifest.py" "$TREE" > "$OUT/smoke.manifest"
sha256sum "$OUT/smoke.img" | cut -d' ' -f1 > "$OUT/smoke.img.sha256"
echo "make-test-image: $OUT/smoke.img ($IMAGE_MIB MiB), $(wc -l < "$OUT/smoke.manifest") manifest entries"
