# Licences

What the app's native library (`libabfs_app.so`) and its two APKs, and the Android smoke test's
library (`libabfs_android_smoke.so`) and APK contain, with the licence of each part. An inventory, not a decision: nothing is distributed, and the
owner decides the open questions before any publication ([gaps](gaps.md) G15, G17). The Rust
and Java lists come from `scripts/licences.sh` (cargo metadata and the Gradle lockfile); run it
after a dependency change and update this file. Taken 2026-12-19, at upstream 66f0d49 with
`patches/`; the counts and the APKs updated 2026-12-20 (session g5-s8-provider).

## Our code and the engine

| Part | Licence (SPDX) | Note |
|---|---|---|
| This repository's code (`scripts/`, `tools/`) | `GPL-2.0-only` | the app follows the engine (AGENTS.md section 1.6) |
| bcachefs-tools at the pin, and `patches/` (crates `bcachefs-kernel`, `-errno`, `-futex`, `-shim`, `-vstructs`) | `GPL-2.0-only` | `COPYING` is GPL v2; the files say `GPL-2.0`, the old id for the same; the crates' `Cargo.toml` name none |
| `pin-init` 0.3.0 (Rust-for-Linux's, from git as upstream's lockfile pins it) | `Apache-2.0 OR MIT` | |
| `third_party/linux-keyutils` 0.2.6, with one change ([PROVENANCE](../third_party/linux-keyutils/PROVENANCE)) | `Apache-2.0 OR MIT` | |

## Rust crates linked into the .so

69 crates reach `libabfs_app.so` as normal dependencies for `aarch64-linux-android` (the linker
may drop unused code; this counts what can be linked); the smoke library has the same plus
`abfs-smoke-walk`, 70. Our own among them (`GPL-2.0-only`): `abfs-app`, `abfs-android-glue`,
`abfs-block-source`, `abfs-fs-read` (and the smoke library's two). Apart from the parts above, every one is
under a permissive licence, each expression offering MIT:

| Licence (as the crate states it) | Crates |
|---|---|
| `MIT OR Apache-2.0`, `Apache-2.0 OR MIT`, `MIT/Apache-2.0` | 47, among them jni-sys, libc, the RustCrypto crates (chacha20, poly1305, scrypt, sha2, ...), uuid, zeroize, g2p, sum-refinements |
| `Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT` | linux-raw-sys, rustix (the engine's, and since G22 a direct dependency of the library, since plan-goal5 S7 through `tools/android-glue`: stderr to logcat; since plan-goal5 S4 of `tools/block-source` on Android and Linux: the usbfs ioctls, E3) |
| `MIT` | owo-colors, twox-hash, and since 66f0d49 bitvec (upstream's git fork), funty (upstream's git fork), radium, tap, wyz |
| `0BSD OR MIT OR Apache-2.0` | adler2 |
| `BSD-2-Clause OR Apache-2.0 OR MIT` | zerocopy |
| `MIT OR Zlib OR Apache-2.0` | miniz_oxide |
| `Unlicense OR MIT` | memchr |

Build time only, not in the library: 14 proc-macro crates and their dependencies (syn, quote,
proc-macro2, unicode-ident `(MIT OR Apache-2.0) AND Unicode-3.0`, bitfield-struct and nestify
`MIT`, upstream's `bcachefs-cstruct-macros` and `pin-init-internal`, and others `MIT OR
Apache-2.0`). The full lists, crate by crate: `scripts/licences.sh`.

## Linked from the toolchain

| Part | Licence (SPDX) | How |
|---|---|---|
| Rust's standard library (1.100.0) | `MIT OR Apache-2.0` | static |
| LLVM libunwind and compiler-rt builtins, from NDK r27c | `Apache-2.0 WITH LLVM-exception` | static (the library defines `_Unwind_*`) |
| libc, libdl, libz (the device's) | Android's system libraries | dynamic, not in the APK (`android-build.sh` checks the `NEEDED` list) |

## C libraries linked statically

Built by `scripts/android-deps.sh` from the pinned sources; licences from their `LICENSE` files.

| Library | Version | Licence (SPDX) | Note |
|---|---|---|---|
| liburcu (`urcu`, `urcu-common`) | 0.15.3 | `LGPL-2.1-or-later` | static linking into a GPL-2.0 program is allowed: the LGPL lets the work be conveyed under the GPL |
| lz4 (the library) | 1.10.0 | `BSD-2-Clause` | |
| zstd | 1.5.7 | `BSD-3-Clause OR GPL-2.0-only` | |

## The APK

| Part | Licence (SPDX) | Note |
|---|---|---|
| The app's Java glue (`tools/app`: 4 files, and 1 more in the debug APK) and resources | `GPL-2.0-only` | |
| `libabfs_app.so` (the debug APK's built with the feature `debug-image`) | as above | |
| The smoke app's Java glue (1 file) and resources | `GPL-2.0-only` | |
| `libabfs_android_smoke.so` | as above | |

No Java library is in any APK: the `debugRuntimeClasspath` and `releaseRuntimeClasspath` of both
projects are empty, so no kotlin-stdlib, no
`org.jetbrains:annotations` and no AndroidX (Kotlin dropped, owner decision 2026-12-17; G17 closed).
The smoke app's debug build's `classes*.dex` also hold the D8 compiler's own synthetic helper classes
(`com.android.tools.r8.*`) and stubs of `android.*` API classes. The Java glue's size and the APK's runtime
libraries are printed by `scripts/licences.sh`, which fails on a Kotlin file in the repository;
their growth goes to the owner (AGENTS.md section 2).

## Not distributed

The development tools are not shipped and are not in this inventory: the JDK, Gradle, the
Android Gradle plugin, the SDK and NDK, shellcheck (GPL version 3), Python.
