# HANDOFF

Current state only, at most 60 lines (AGENTS.md section 10). History is in
[docs/agents/devlog.md](docs/agents/devlog.md).

## State: session g9-ci-fix (done, ready for the owner's `git push`)
Brief: make hosted CI and Build green after the first GitHub Actions run (2026-12-20).

- **Committed:** e77e674 (host-smoke on the runner), 742913c (Gradle verification metadata), and
  this bookkeeping commit (works.md, devlog, HANDOFF).
- **no-passphrase hang (CI / Host smoke test):** cause read in the engine
  (`fs/util/prompt/userspace.rs`): given no key, the open asks the keyring, then a prompt; stdin
  on /dev/null means "started by init", so it runs `systemd-ask-password --timeout=0`. The runner
  runs systemd, so the question waits for an agent until the 300 s timeout; this container has no
  systemd, so the tool fails at once (why it passed here). The hang itself was not reproduced here.
  Fix in `tools/fs-read` (`user_key`): it reads the superblock and refuses an encrypted one with
  no passphrase (`no_encryption_key`) before the open, so the engine never prompts (also true for
  the app; its doc comment already claimed "no keyring is asked"). host-smoke now expects
  "no passphrase was given: no_encryption_key". Now exits 1 in 0.015 s with stdin /dev/null under
  `setsid`.
- **huge-file (`truncate ... File too large`):** the script tries 1P, then 8T, then 1T (ext4
  caps a file at 16 TiB), all over the 64 GiB budget; none taken is a logged `SKIP`. Locally 1P
  is still used (btrfs); 8T checked by hand: refused over budget, exit 1.
- **Build / Android:** six entries missing from both projects' `verification-metadata.xml` on a
  cold cache: the four of the CI log plus `groovy-bom-4.0.29.pom` (tools/app, `:androidLintTool`)
  and `junit-bom-5.13.3.pom`. Gradle wrote them on an empty `GRADLE_USER_HOME` per project
  (additions only); each sha256 matched the file downloaded from repo1.maven.org, whose `.sha1`
  matched too. A verify-only build of both on empty homes passed (works.md).
- **Gates (here, 2026-12-20):** lint.sh ok; `scripts/ci.sh` at 742913c (20:38Z): "passed: 7
  gates" (log `/var/tmp/abfs/logs/ci-g9-ci-fix.log`); docs-check ok. Nothing on the tablet.

## Exact next step
1. The owner: `git push` (main); watch CI (Host smoke test: `no-passphrase` and the huge-file size
   it took are in its log) and Build / Android (cold Gradle cache). SonarCloud: Automatic
   Analysis is off now, so its job should run.
2. Next session: the S10 review of goal 5 (plan-goal5 S10), then the ROADMAP goal 5 checkmark and
   G26's closure.

## For the owner
- **If Build still fails verification**, the runner resolved a file not seen here: the error
  names it; add it as in docs/android-build.md (empty `GRADLE_USER_HOME`), check it against Maven
  Central.
- **Two suppression reasons differ from the brief** (choices.md 2026-12-20, session g5-s10):
  S7688 suppressed as a style preference; e4 may never match. Say if you prefer `[[` conversion.
- **G34:** ctutils 0.4.2 (`RUSTSEC-2026-0385`) in both lockfiles, serde_json 1.0.150 upstream;
  the workflows ignore exactly these ids. Recommended: a lock patch in `patches/` (ctutils 0.4.4,
  rustix 1.1.6, serde_json 1.0.157).
- Engine jobs need `ubuntu-26.04` (upstream's `format` refuses 24.04's libblkid).
- Java (E8): no Java file or library changed this session.
- Still open: G33 (a symlink to a directory does not open).
