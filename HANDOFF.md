# HANDOFF

Current state only, at most 60 lines (AGENTS.md section 10). History is in
[docs/agents/devlog.md](docs/agents/devlog.md).

## State: session g9-ci-sonarcloud (done, ready for the owner's `git push`)
Brief: GitHub CI, SonarCloud CI scan and README badges as winbcachefs (owner, 2026-12-20; G9).

- **Committed:** a478187 (`usb-provider-smoke.sh`: `errors-too`, the fix of the tablet's
  `--phase both` exit 0), 2939502 (audit, dependency review, `tools/deny.toml`, G34), 029c0b8
  (SonarCloud), fbeec92 (CI, Build, CodeQL), 68d229c (badges), 5152b87 (decision, choices, works).
- **Workflows** (`.github/workflows/`, actions pinned by SHA, each checked against its tag;
  `permissions: contents: read` unless CodeQL needs more; concurrency cancels older runs):
  - `ci.yml`: docs-check, keyutils-check, actionlint, lint.sh, host `cargo check` + `tools/`
    unit tests, host-smoke.sh; calls audit, then SonarCloud.
  - `build.yml`: android-ndk.sh, android-check.sh, android-build.sh; uploads both APKs (14 days).
  - `sonarcloud.yml`: runs when `SONAR_TOKEN` is set; `scripts/sonar-reports.sh` (new) writes
    `clippy-report.json` and `lcov.info` for `tools/`; `sonar.java.binaries` an empty directory.
  - `codeql.yml` (Rust, Java, Python, Actions; `bcachefs-tools/` ignored), `audit.yml` (cargo
    audit on both lockfiles, cargo deny on `tools/`), `dependency-review.yml` (pull requests).
  - Composite actions `setup-rust`, `setup-engine`; `.github/actionlint.yaml` (ubuntu-26.04).
- **`sonar-project.properties`:** `windwerfer_androidbcachefs`, org `windwerfer`; exclusions
  `target/**,**/target/**,Cargo.lock,bcachefs-tools/**` plus `third_party/**` (vendored crate).
- **Badges:** README top, the winbcachefs `<p>` flat-square rows (CI, Build, GPL-2.0 / SonarCloud,
  Quality Gate, CodeQL).
- **Checked here (2026-12-20):** actionlint 1.7.12 with shellcheck 0.10.0: 0 errors in 6 files;
  `cargo audit` both commands as in audit.yml: exit 0; cargo-deny 0.22.3 on `tools/`: all four
  checks ok; `scripts/sonar-reports.sh /tmp/sonar-check` exit 0 (2 clippy messages, both in
  `bcachefs-tools/`; lcov 27 files, all `tools/`; 135 tests passed, 2 ignored); the clippy path
  rewrite tested on a made-up message; lint.sh ok; docs-check ok; `scripts/ci.sh` on 5152b87
  (18:59Z) "passed: 7 gates" (log `/var/tmp/abfs/logs/ci-g9-ci-sonarcloud.log`).
- **Not run:** nothing has run on GitHub. ROADMAP goal 5 not ticked (next session: S10 review).

## Exact next step (the owner)
1. `git push` (main). Then watch Actions: CI, Build, CodeQL, Audit, SonarCloud.
2. GitHub settings: CodeQL "Default setup" must be **off** (it rejects `codeql.yml`).
3. If a run fails, a session fixes it from the job log.

## For the owner
- **G34 (new):** `cargo audit` finds ctutils 0.4.2 (`RUSTSEC-2026-0385`, a vulnerability) in both
  lockfiles, and serde_json 1.0.150 (3 advisories; upstream CLI only) upstream. `tools/` cannot
  move alone (tools-sync.sh). The workflows ignore exactly these ids. Recommended: a lock patch in
  `patches/` bumping ctutils 0.4.4, rustix 1.1.6, serde_json 1.0.157, as winbcachefs did; this
  brief forbade touching `patches/`.
- Engine jobs need `ubuntu-26.04` (upstream's `format` refuses 24.04's libblkid); winbcachefs uses
  the same label.
- Not added: Dependabot (a cargo bump of `tools/` alone fails tools-sync.sh); caching of the
  target trees (too large) and of the pinned downloads.
- Java (E8): no Java change. New tools are CI-only, never shipped: cargo-audit, cargo-deny,
  cargo-llvm-cov, actionlint (fetched by the workflows).
- Still open from before: AGENTS.md section 3 has no rows for hosted CI, `usb-smoke.sh` and
  `usb-provider-smoke.sh`, and "no Java gates yet" is stale; block-source.md layer 5 needs a USB
  sentence; G33 (symlink to a directory does not open).
