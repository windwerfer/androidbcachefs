#!/bin/bash
# SPDX-License-Identifier: GPL-2.0
# Cross-build the C libraries os/linux_user/shim/build.rs asks pkg-config for
# into $ABFS/sysroot: liburcu, lz4, zstd. zlib is the NDK's and only needs a .pc.
# A library is skipped when the installed one has the pinned version.
# usage: scripts/android-deps.sh
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
# shellcheck source=scripts/android-env.sh
. "$ROOT/scripts/android-env.sh"

URCU=0.15.3
LZ4=1.10.0
ZSTD=1.5.7
DL=$ABFS/dl
BUILD=$ABFS/build
CC=$CC_aarch64_linux_android
AR=$AR_aarch64_linux_android
RANLIB=$(dirname "$CC")/llvm-ranlib
mkdir -p "$DL" "$BUILD" "$SYSROOT/lib/pkgconfig" "$SYSROOT/include"

have() {
  [ "$(PKG_CONFIG_LIBDIR=$SYSROOT/lib/pkgconfig pkg-config --modversion "$1" 2>/dev/null)" = "$2" ]
}

# unpack URL SHA256: check the download and unpack it into an empty directory, left in SRC.
unpack() {
  local file=$DL/${1##*/}
  if ! echo "$2  $file" | sha256sum -c --status 2>/dev/null; then
    curl -sSfL -o "$file" "$1"
    echo "$2  $file" | sha256sum -c --quiet
  fi
  SRC=$BUILD/$(basename "${file%.tar.*}")
  rm -rf "$SRC"
  mkdir "$SRC"
  tar xf "$file" -C "$SRC" --strip-components=1
}

if ! have liburcu "$URCU"; then
  unpack "https://lttng.org/files/urcu/userspace-rcu-$URCU.tar.bz2" \
    26687ec84e3e114759454c884a08abeaf79dec09b041895ddf4c45ec150acb6d
  (
    cd "$SRC"
    ./configure -q --host=aarch64-linux-android --prefix="$SYSROOT" --disable-shared --with-pic \
      CC="$CC" AR="$AR" RANLIB="$RANLIB"
    make -s -j"$(nproc)" -C src
    make -s -C include install >/dev/null
    make -s -C src install >/dev/null
  )
fi

if ! have liblz4 "$LZ4"; then
  unpack "https://github.com/lz4/lz4/releases/download/v$LZ4/lz4-$LZ4.tar.gz" \
    537512904744b35e232912055ccf8ec66d768639ff3abe5788d90d792ec5f48b
  make -s -C "$SRC/lib" install PREFIX="$SYSROOT" TARGET_OS=Android BUILD_SHARED=no MOREFLAGS=-fPIC \
    CC="$CC" AR="$AR"
fi

if ! have libzstd "$ZSTD"; then
  unpack "https://github.com/facebook/zstd/releases/download/v$ZSTD/zstd-$ZSTD.tar.gz" \
    eb33e51f49a15e023950cd7825ca74a4a2b43db8354825ac24fc1b7ee09e6fa3
  make -s -j"$(nproc)" -C "$SRC/lib" install-static install-includes install-pc \
    PREFIX="$SYSROOT" MOREFLAGS=-fPIC CC="$CC" AR="$AR"
fi

cat >"$SYSROOT/lib/pkgconfig/zlib.pc" <<EOF
Name: zlib
Description: the NDK's zlib
Version: $(sed -n 's/^#define ZLIB_VERSION "\([0-9.]*\).*/\1/p' "$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/sysroot/usr/include/zlib.h")
Libs: -lz
EOF

for lib in liburcu liblz4 libzstd zlib; do
  echo "android-deps: $lib $(PKG_CONFIG_LIBDIR=$SYSROOT/lib/pkgconfig pkg-config --modversion "$lib")"
done
