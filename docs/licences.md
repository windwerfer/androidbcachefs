# Licences

What the app's native library (`libabfs_app.so`) and its two APKs, and the Android smoke test's
library (`libabfs_android_smoke.so`) and APK contain, with the licence of each part. An inventory, not a decision: nothing is distributed, and the
owner decides the open questions before any publication ([gaps](gaps.md) G15, G17). The Rust
and Java lists come from `scripts/licences.sh` (cargo metadata and the Gradle lockfile); run it
after a dependency change and update this file. Taken 2026-12-19, at upstream 66f0d49 with
`patches/`; the APKs updated 2026-12-20 (session g5-s8-provider), the Rust crates 2026-12-25 (sessions s4 and s5).

**The rule:** a crate that offers only Apache-2.0 does not fit the GPL-2.0-only engine
([plan-goal6](agents/plan-goal6.md) section 2). `tools/deny.toml` has the allowed licences, without plain
`Apache-2.0`; a crate that offers another one beside it passes by that. `scripts/licences.sh` holds to that list the crates
of both libraries and the proc macros they use at build time with what those need, and fails otherwise. It does not look at what
build scripts need; `cargo deny`, in hosted CI, looks at the whole workspace, so at that too. It has one exception, clang-sys
(Apache-2.0 only): bindgen uses it in a build script of the engine, it is not linked.

## Our code and the engine

| Part | Licence (SPDX) | Note |
|---|---|---|
| This repository's code (`scripts/`, `tools/`) | `GPL-2.0-only` | the app follows the engine (AGENTS.md section 1.6) |
| bcachefs-tools at the pin, and `patches/` (crates `bcachefs-kernel`, `-errno`, `-futex`, `-shim`, `-vstructs`) | `GPL-2.0-only` | `COPYING` is GPL v2; the files say `GPL-2.0`, the old id for the same; the crates' `Cargo.toml` name none |
| `pin-init` 0.3.0 (Rust-for-Linux's, from git as upstream's lockfile pins it) | `Apache-2.0 OR MIT` | |
| `third_party/linux-keyutils` 0.2.6, with one change ([PROVENANCE](../third_party/linux-keyutils/PROVENANCE)) | `Apache-2.0 OR MIT` | |

## Rust crates linked into the .so

113 crates reach `libabfs_app.so` as normal dependencies for `aarch64-linux-android` (the linker
may drop unused code; this counts what can be linked). The smoke library has 70: none of the 44 that came with egui
(`abfs-ui` among them), and `abfs-smoke-walk`. Our own in the app's library (`GPL-2.0-only`): `abfs-app`, `abfs-ui`,
`abfs-android-glue`, `abfs-block-source`, `abfs-fs-read` and `unicode-general-category` (below). Apart from the parts
above, the crates are:

| Licence (as the crate states it) | Crates |
|---|---|
| `MIT OR Apache-2.0`, `Apache-2.0 OR MIT`, `MIT/Apache-2.0` | 81 with the two of the table above, among them jni-sys, libc, the RustCrypto crates (chacha20, poly1305, scrypt, sha2, ...), uuid, zeroize, g2p, sum-refinements; for the screens egui, egui_glow, epaint, emath, ecolor, accesskit, skrifa, vello_cpu, kurbo |
| `Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT` | linux-raw-sys, rustix (the engine's, and since G22 a direct dependency of the library, since plan-goal5 S7 through `tools/android-glue`: stderr to logcat; since plan-goal5 S4 of `tools/block-source` on Android and Linux: the usbfs ioctls, E3) |
| `MIT` | owo-colors, twox-hash, and since 66f0d49 bitvec (upstream's git fork), funty (upstream's git fork), radium, tap, wyz; for the screens harfrust |
| `0BSD OR MIT OR Apache-2.0` | adler2 |
| `BSD-2-Clause OR Apache-2.0 OR MIT` | zerocopy |
| `MIT OR Zlib OR Apache-2.0`, `Zlib OR Apache-2.0 OR MIT`, `MIT OR Apache-2.0 OR Zlib` | miniz_oxide; for the screens bytemuck, glow |
| `Unlicense OR MIT` | memchr |
| `Apache-2.0 OR GPL-2.0-only` | self_cell (screens): taken under GPL-2.0-only |
| `Unicode-3.0`, `(MIT OR Apache-2.0) AND Unicode-3.0` | yoke, zerofrom; unicode-properties (screens) |
| `Zlib` | foldhash (screens) |

**`unicode-general-category`** is Apache-2.0 only on crates.io, and epaint needs it. `tools/unicode-general-category`, our own code
under GPL-2.0-only, takes its place (`[patch.crates-io]` in `tools/Cargo.toml`; owner decision 2026-12-22): one function that passes
the question on to `unicode-properties`. `scripts/egui-helper-check.sh` compares it with the original for every character.

**Fonts:** none is in the library. egui's feature `default_fonts` is off, the app reads the device's (`/system/fonts`, `tools/app/rust/src/view/font.rs`) and copies none. The tests and the
pictures of `tools/ui` use Hack (`MIT` and Bitstream Vera) and Ubuntu Light (`Ubuntu-font-1.0`) from the crate
`epaint_default_fonts`, a development dependency: not linked, not copied into the repository.

**OpenGL ES** is Android's own: the library links the system's `libEGL.so` and asks it for each function. The lock also names
slotmap (`Zlib`) and web-sys (`MIT OR Apache-2.0`), which glow and egui_glow need in a browser only: never built here.

Build time only, not in the library: 21 proc-macro crates and their dependencies (syn, quote,
proc-macro2, unicode-ident `(MIT OR Apache-2.0) AND Unicode-3.0`, bitfield-struct and nestify
`MIT`, yoke-derive and zerofrom-derive `Unicode-3.0`, upstream's `bcachefs-cstruct-macros` and `pin-init-internal`, and others `MIT OR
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
| The app's Java glue (`tools/app`: 5 files, and 1 more in the debug APK) and resources | `GPL-2.0-only` | |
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
