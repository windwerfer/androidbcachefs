# SPDX-License-Identifier: GPL-2.0-only
# The manifest of a directory tree, on stdout: one line per entry below DIR, sorted by path,
# tab-separated: type (d, f, l), size in bytes (- for a directory), sha256 (of the content; of the
# target for a symlink; - for a directory), path relative to DIR, symlink target (- otherwise).
# Names are written as the bytes they are. This comment defines the format;
# tools/smoke-walk/src/manifest.rs writes the same (host-smoke.sh checks it).
# usage: python3 -I scripts/tree-manifest.py DIR
import hashlib
import os
import sys


def entry(root, full):
    rel = os.path.relpath(full, root)
    if os.path.islink(full):
        target = os.readlink(full)
        return [b"l", b"%d" % len(target), hashlib.sha256(target).hexdigest().encode(), rel, target]
    if os.path.isdir(full):
        return [b"d", b"-", b"-", rel, b"-"]
    if os.path.isfile(full):
        with open(full, "rb") as f:
            data = f.read()
        return [b"f", b"%d" % len(data), hashlib.sha256(data).hexdigest().encode(), rel, b"-"]
    sys.exit("tree-manifest: %s: neither a file, a directory nor a symlink" % os.fsdecode(full))


def main():
    if len(sys.argv) != 2:
        sys.exit("usage: python3 -I scripts/tree-manifest.py DIR")
    root = os.fsencode(sys.argv[1])
    rows = []
    for d, dirs, files in os.walk(root):
        rows += [entry(root, os.path.join(d, name)) for name in dirs + files]
    rows.sort(key=lambda r: r[3])
    for r in rows:
        sys.stdout.buffer.write(b"\t".join(r) + b"\n")


main()
