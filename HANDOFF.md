# HANDOFF

Current state only, at most 60 lines (AGENTS.md section 10). History is in
[docs/agents/devlog.md](docs/agents/devlog.md).

## State: Kotlin dropped; goals 1, 2, 3 met; G10 S1-S4 built; the new app not run on the tablet
- Session drop-kotlin (2026-12-19). 124c7b2: owner decision 2026-12-17 "drop Kotlin" in
  decisions.md. f184b52: `tools/android-smoke/rust` has one JNI call,
  `SmokeActivity.runSmoke(filesDir): String`. Rust opens `smoke.img` read-only, reads it through
  `FileSource::from_fd` (D7, as in S4), writes `result.manifest` / `result.error` whole (`.tmp`,
  rename), logs the same logcat lines (tag `abfs-smoke`, `NAME: line`, `done: NAME, N bytes`)
  and returns the screen text. It throws nothing: errors are `opening smoke.img: ...` or
  `engine: ...`, and the panic catch and poisoning are unchanged. `readTree` and `EngineException`
  are gone. Java: `SmokeActivity.java`, 35 lines; it loads the library and calls `runSmoke` on a
  worker thread, then shows the returned text. No egui here: the smoke runner has no real UI.
- Gradle: the Kotlin plugin, built-in Kotlin (`android.builtInKotlin=false`), the Kotlin compiler
  setting and `-Pkotlin.project.persistent.dir` are removed. The lockfiles were rewritten offline
  and only drop entries. Verification metadata is unchanged; it keeps the now-unused Kotlin plugin
  marker POM entry. `debugRuntimeClasspath` is empty, so there is no kotlin-stdlib and no
  `org.jetbrains:annotations`. The APK has no `kotlin/` entry and no Kotlin class. 0 `.kt` files.
  G17 closed.
- `scripts/licences.sh` (and ci.sh) print the Java glue size, fail on a `.kt` file. Docs: AGENTS.md, android-build.md, licences.md, gaps G11/G15/G16/G17, jni-boundary.md and
  code-quality.md (rules for Kotlin are now rules for the Java glue), contracts README,
  choices.md, works.md row, devlog.
- Gates at a5d4fc3: `cargo test --locked` in `tools/`: 19 passed (3 new android-smoke, 9
  block-source, 7 host-smoke). `scripts/android-build.sh` exit 0 (log
  `/var/tmp/abfs/logs/android-build-drop-kotlin.log`). `scripts/ci.sh` exit 0, "passed: 7 gates",
  including docs-check, android-check, android-build and lint (log
  `/var/tmp/abfs/logs/ci-drop-kotlin.log`). The first ci.sh run, started in the background, stopped
  6 s into android-build's Gradle step: no FAIL line, and the `echo` after it did not run, so the
  process looks killed rather than failed (log `ci-drop-kotlin-run1-killed.log`). Rerun in the
  foreground: passed.
- Not run: `scripts/android-smoke.sh` (the tablet; not in this brief). Patches 0001-0009,
  `bcachefs-tools/` and the pin unchanged. No new crate. Uncommitted: nothing.
- Earlier state unchanged: the S4 read path is built but not proved on the tablet; the app
  `org.androidbcachefs.smoke` (the Kotlin build) is still installed there. Canary: 0001 conflicts
  at upstream 66f0d49 (G9). G19 images not made.

## For the owner
- **Go-ahead wanted:** one `scripts/android-smoke.sh` run on the tablet. It proves S4 and the
  Java + Rust app in one run.
- **AGP needs the Kotlin Gradle plugin anyway:** AGP 9.5.3's POM asks for
  `kotlin-gradle-plugin` 2.2.10 on the build classpath, even with no Kotlin. Dropping only the
  plugin line would have fetched 2.2.10, so a `classpath` constraint holds it at the cached 2.5.0
  (build tool only, not in the APK; choices.md). The options are to keep this, or to accept a
  download of 2.2.10.
- **Changed failure mode:** if the native library does not load, the app now crashes (the crash
  buffer shows it in android-smoke.sh) instead of writing `result.error`.
- Gradle's own scripts are still Kotlin DSL (`*.gradle.kts`, not in the APK); Groovy if wanted.
- From earlier sessions, still open: contract wording (block-source.md layer 3, empty
  `REQ_PREFLUSH`); "flushes are counted" only partly met; the B11 contract change (one
  constructor, R22); upstream bug (`format` with a passphrase skips `--source`, not reported);
  G15 (uniffi, jni-sys licences) before any publication; G2 (keyutils fix upstream); moving the
  pin means redoing 0001.

## Exact next step
With the owner's go-ahead only: `scripts/android-smoke.sh` on the tablet (background, log
`/var/tmp/abfs/logs/android-smoke.log`), to prove S4 and the Java + Rust app. On success, record
it in works.md and close the Android part of G10. Without the go-ahead: the next unmet goal in
ROADMAP.md, and the gaps that block it.
