# HANDOFF

Current state only, at most 60 lines (AGENTS.md section 10). History is in
[docs/agents/devlog.md](docs/agents/devlog.md).

## For the manager (NEED_MANAGER)
- **block-source.md *Read-only* layer 5** says neither source holds a write handle. The usbfs fd
  is open for writing, as usbfs needs (recalled, not checked), so smoke-walk skips the fdinfo check
  for a USB source (8f3afe4). Layer 5 needs a USB sentence (a contract change, not made).
- **AGENTS.md section 3** has no row for `scripts/usb-smoke.sh` (a device gate like android-smoke);
  not added. Its sentence "There are no Java gates yet (Android lint, formatter: gap G16)" and
  code-quality.md *Gates* ("no Android lint") are stale since ced1606: android-build.sh runs
  Android lint on `tools/app` (factual corrections, not made: outside this brief's files).

## For the owner
- **Java growth (E8), as reported by `scripts/licences.sh`:** `tools/app/src/main` 4 files, 434
  lines; `tools/app/src/debug` 1 file, 35 lines (debug APK only); the smoke app 150 lines; no Java
  library in any APK.
- **Hardware for S5 and S9:** the E12 stick made as `docs/usb-stick.md` says; an OTG adapter that
  carries data; adb over Wi-Fi. If Android offers to set up or format the stick, decline (G30;
  it did not on 2026-12-20).
- **Linux constants still unverified** (choices 2026-12-19): usb-storage `max_sectors` 240,
  `SD_TIMEOUT` 30 s, `SD_MAX_RETRIES` 5, GET MAX LUN 10 s, reset 5 s.
- Still open from before: CI local only (G9); finding 45; `Aligned` upstream (D3); minSdk in
  `android-ndk.sh`; AGP's Kotlin Gradle plugin; the app crashes if the library does not load; B11;
  upstream `format --source` passphrase bug; G15; G2.

## State: session g5-s5c-usb-probe-doc (done, docs only)
- **S5 closed:** the owner's two tablet runs of 2026-12-20 (`usb-smoke.sh --no-install`, phases
  walk and unplug, both `passed`; logs `/var/tmp/abfs/logs/usb-smoke-{walk,unplug}.log`) written
  up in `docs/probes/usb.md`: the 15-entry walk matched the manifest (8.108 s); a pull gave
  `EPROTO`, a clean `data_read_io_err` and the app alive; vold made no volume, no format
  notification (owner). works.md *USB smoke test*, G24 and G30 answered, plan S5 done, pitfalls,
  usb-stick.md.
- **Not done:** `docs/probes/usb.md` is not in docs-check.sh's `REQUIRED` list (a script change,
  outside this docs-only brief).
- **Earlier, still true (g5-s8-provider):** the app (`tools/app`) has never run on the tablet:
  its JNI layer, `content query` on the image root under `MANAGE_DOCUMENTS`, the DUMP-guarded
  activity and the detach receiver are untested there.
- **Uncommitted:** nothing (only `tools/target/`, not ours).
- **Ran (dev container, 2026-12-20):** `scripts/docs-check.sh` ok. Nothing on the tablet.

## Exact next step
1. Next coding session: `g5-s9-e2e` (plan-goal5 S9): `scripts/usb-provider-smoke.sh` with the
   owner's stick (owner present): root listed, all documents walked through the provider, each
   file read with `content read` and hashed against the manifest, mode `"w"` refused, the root
   gone after unplug (expect `EPROTO`/`ENODEV`, probes/usb.md); ROADMAP goal 5, works.md. Its
   first step can be the debug image root on the tablet (docs/android-build.md *The app*), if its
   brief allows the tablet.
