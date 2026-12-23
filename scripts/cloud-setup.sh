#!/bin/bash
# SPDX-License-Identifier: GPL-2.0-only
# Make a new Linux x86_64 cloud container (Ubuntu 24.04 with rustup, as root) ready for this project's
# jobs (docs/agents/cloud-jobs.md). Only for that throwaway machine: it installs packages with apt, so
# it refuses to start without --cloud-computer, on another system, or as another user than root.
# Safe to run again: what is there is skipped. Later jobs run: . $ABFS/cloud-env.sh
# usage: scripts/cloud-setup.sh --cloud-computer COMMIT
#        (full sha; ABFS defaults to /var/tmp/abfs, REPO to /var/tmp/abfs-repo)
set -euo pipefail
[[ $# -eq 2 && "$1" = --cloud-computer && "$2" =~ ^[0-9a-f]{40}$ ]] ||
  { echo "usage: scripts/cloud-setup.sh --cloud-computer COMMIT (40 hex digits)" >&2; exit 2; }
COMMIT=$2
export ABFS=${ABFS:-/var/tmp/abfs}
REPO=${REPO:-/var/tmp/abfs-repo}
URL=https://github.com/windwerfer/androidbcachefs
say() { echo "cloud-setup: $*"; }
die() { say "FAIL: $*" >&2; exit 1; }

wrong=()
os=$(. /etc/os-release && echo "${ID-} ${VERSION_ID-}")
[[ "$os" = "ubuntu 24.04" ]] || wrong+=("the system is $os, not ubuntu 24.04")
[[ "$(uname -m)" = x86_64 ]] || wrong+=("the processor is $(uname -m), not x86_64")
[[ "$EUID" -eq 0 ]] || wrong+=("the user is not root")
[[ ${#wrong[@]} -eq 0 ]] || die "not the cloud computer, nothing done:$(printf ' %s;' "${wrong[@]}")"

trap 'say "FAIL: line $LINENO: $BASH_COMMAND" >&2' ERR
for t in curl git python3 rustup; do command -v "$t" > /dev/null || die "no $t: this script expects it in the image"; done

# 1. Every host the setup and a first scripts/ci.sh download from.
HOSTS=(http://archive.ubuntu.com/ubuntu/dists/noble/Release http://security.ubuntu.com/ubuntu/dists/noble-security/Release
  https://github.com/koalaman/shellcheck/releases/download/v0.10.0/shellcheck-v0.10.0.linux.x86_64.tar.xz
  https://codeload.github.com/util-linux/util-linux/tar.gz/refs/tags/v2.40.4 https://static.rust-lang.org/rustup/release-stable.toml
  https://index.crates.io/config.json https://static.crates.io/crates/cfg-if/cfg-if-1.0.0.crate
  https://dl.google.com/dl/android/maven2/index.html https://services.gradle.org/versions/current
  https://plugins.gradle.org/m2/ https://lttng.org/files/urcu/
  https://maven-central.storage-download.googleapis.com/maven2/org/apache/groovy/groovy/4.0.29/groovy-4.0.29.pom)
blocked=()
for u in "${HOSTS[@]}"; do
  code=$(curl -sSIL -m 20 --retry 2 -o /dev/null -w '%{http_code}' "$u" 2> /dev/null) || true
  # 429: the host answers, but asks for fewer requests.
  [[ "$code" =~ ^(200|429)$ ]] || { h=${u#*//}; blocked+=("${h%%/*} ($code)"); }
done
[[ ${#blocked[@]} -eq 0 ]] || die "hosts blocked or not answering: ${blocked[*]}"
say "all ${#HOSTS[@]} addresses answer"

# 2. Packages: what the engine links and bindgen need, and what libblkid's autogen.sh needs.
PKGS=(build-essential pkg-config libclang-dev libblkid-dev liblz4-dev liburcu-dev libzstd-dev zlib1g-dev libxxhash-dev
  unzip bzip2 xz-utils autoconf automake autopoint libtool gettext bison flex)
missing=()
for p in "${PKGS[@]}"; do
  [[ "$(dpkg-query -W -f='${db:Status-Status}' "$p" 2> /dev/null || true)" = installed ]] || missing+=("$p")
done
if [[ ${#missing[@]} -gt 0 ]]; then
  say "installing ${missing[*]}"
  apt-get -qq update
  DEBIAN_FRONTEND=noninteractive apt-get -qq install -y "${missing[@]}" > /dev/null
fi

# 3. The repository at COMMIT. docs-check.sh wants its hook on; apply-patches.sh wants an identity.
[[ -d "$REPO/.git" ]] || git clone -q "$URL.git" "$REPO"
cd "$REPO"
if [[ "$(git rev-parse HEAD)" != "$COMMIT" ]]; then
  [[ -z "$(git status --porcelain)" ]] || die "$REPO has uncommitted changes"
  git cat-file -e "$COMMIT^{commit}" 2> /dev/null || git fetch -q origin "$COMMIT"
  git checkout -q --detach "$COMMIT"
fi
git config core.hooksPath .githooks
[[ -n "$(git config user.name || true)" ]] || git config user.name placeholder
[[ -n "$(git config user.email || true)" ]] || git config user.email placeholder@example.invalid

# 4. The pinned Rust (rust-toolchain.toml), with what lint.sh needs.
read -r RUST TARGETS < <(python3 -Ic 'import tomllib
t = tomllib.load(open("rust-toolchain.toml", "rb"))["toolchain"]; print(t["channel"], ",".join(t["targets"]))')
rustup -q toolchain install "$RUST" --no-self-update --profile minimal -c rustfmt,clippy -t "$TARGETS"

# 5. The repository's own downloads: NDK, JDK, Gradle, SDK, C libraries for Android, patched engine.
# Gradle takes Google's copy of Maven Central, which itself answers 429 here (decision 2026-12-23). It still
# checks every file against gradle/verification-metadata.xml.
GRADLE_INIT=$ABFS/toolchain/gradle-home/init.d
mkdir -p "$GRADLE_INIT"
cat > "$GRADLE_INIT/google-maven-central.gradle" << 'EOF'
def swap = { if (it instanceof MavenArtifactRepository && it.url.host == 'repo.maven.apache.org')
  it.url = new URI('https://maven-central.storage-download.googleapis.com/maven2/') }
settingsEvaluated { it.pluginManagement.repositories.all(swap); it.dependencyResolutionManagement.repositories.all(swap) }
EOF
scripts/apply-patches.sh
scripts/android-ndk.sh
export ROOT=$REPO
# shellcheck source=/dev/null
. scripts/lib.sh
# shellcheck source=/dev/null
(. scripts/android-toolchain.sh; "$JAVA_HOME/bin/java" -version 2>&1 | head -n 1; "$GRADLE" --version | grep '^Gradle')
scripts/android-deps.sh
for d in bcachefs-tools tools; do (cd "$d" && cargo fetch --locked --quiet); done

# 6. libblkid: `bcachefs format` refuses one older than 2.40.1, and Ubuntu 24.04 has 2.39.3.
BLKID=2.40.4
BLKID_DIR=$ABFS/toolchain/libblkid-$BLKID
if [[ ! -e "$BLKID_DIR/ok" ]]; then
  src=$ABFS/build/util-linux-$BLKID
  rm -rf "$src" "$BLKID_DIR"
  fetch "https://github.com/util-linux/util-linux/archive/refs/tags/v$BLKID.tar.gz" \
    6b94d1ca33b786cd12e90461a3cac1867e7ad10b469e5bc67f4e8f89e3e03a9d "$src" 1
  echo "$BLKID" > "$src/.tarball-version"
  (cd "$src" && ./autogen.sh && ./configure --disable-all-programs --enable-libblkid --disable-static --prefix="$BLKID_DIR" &&
    make -j"$(nproc)" && make install-exec) > "$ABFS/libblkid.log" 2>&1 || die "libblkid: see $ABFS/libblkid.log"
  touch "$BLKID_DIR/ok"
fi

# 7. The one settings file, then the summary; anything missing stops here.
printf 'export %s\n' "ABFS=$ABFS" "ABFS_REPO=$REPO" "CARGO_TARGET_DIR=$ABFS/target" "LD_LIBRARY_PATH=$BLKID_DIR/lib" > "$ABFS/cloud-env.sh"
# shellcheck source=/dev/null
. "$ABFS/cloud-env.sh"
got=$(python3 -Ic 'import ctypes; v = ctypes.c_char_p(); ctypes.CDLL("libblkid.so.1").blkid_get_library_version(ctypes.byref(v), None)
print(v.value.decode())')
[[ "$got" = "$BLKID"* ]] || die "libblkid is $got, not $BLKID"
say "$(rustc -V), $(cargo fmt --version), $(cargo clippy -V)"
# shellcheck source=/dev/null
say "libblkid $got; $(. "$ABFS/env.sh"; "$NDK_BIN/clang" --version | head -n 1)"
say "ready: $(git rev-parse HEAD) in $REPO; settings in $ABFS/cloud-env.sh; free $(df -h --output=avail "$ABFS" | tail -n 1)"
