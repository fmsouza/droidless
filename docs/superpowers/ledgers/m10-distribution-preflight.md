# Pre-flight conflict scan: plan 10 (distribution), tasks 0 to 9

Plan: `docs/superpowers/plans/2026-12-02-m10-distribution.md` (666 lines: Carried into M10, Decisions
D1–D20, the roadmap's "settle first" questions, Global Constraints, Review Focus, File structure,
Tasks 0–9, Self-review notes). Earlier plans are cited as "M9 Dn", and their Global Constraints hold.
Spec: `docs/superpowers/specs/2026-11-30-droidless-design.md`, binding, in particular "Goals"
(L23–38), "Anti-goals" (L53–65), "Constraints" (L67–80), "Credentials and secrets" (L464–542; the
Keychain after an upgrade L510–512, the agent's screen lock L533), "Repository" (L638–681; CI L663–666,
releases L670–676), "Tests and acceptance" (L683–699; root and any umask L696), "Order of work" (L701–734;
"A first run" L714–716) and "Later" (L736–744). Ledger: `docs/superpowers/ledgers/m10-distribution.md`
(one ruling: no task pushes a tag, creates a release or changes a repository setting; I5 waits on
the owner). Branch `m10/distribution` at `7fc171d`, cut from `main` at `c14d362`, read 2026-12-02.
Nothing in the plan or the code was changed.

Checked against the code and the workflows (every path, function, signature, job, file and SHA the
plan names):
- `.github/workflows/{ci,api-drift,codeql,pr-title,security}.yml`, `.github/dependabot.yml`;
- `justfile`, `cliff.toml`, `typos.toml`, `rust-toolchain.toml`, the workspace `Cargo.toml` (its
  `[profile.release]`: `lto`, `panic = "abort"`, `strip = true`), `lanekeep.json`,
  `lanekeep/rules/{actions-pinned,approved-dependencies,http-confined,test-naming,unsafe-confined}.rule.ts`;
- `crates/droidless-core/{Cargo.toml,src/versions.rs,src/versions_test.rs,src/fs.rs,src/fs_test.rs,src/env.rs,src/dirs.rs}`;
- `crates/droidless-sys/{Cargo.toml,src/lib.rs}` and its module list;
- `crates/droidless-cloud/src/{lib,plan,apply,federation,federation_test,fixture}.rs`;
- `crates/droidless-cli/{Cargo.toml,src/cli.rs,src/app.rs,src/registry.rs,src/commands/{cloud,auth}.rs,
  src/commands/{cloud,auth}_test.rs,tests/cli.rs}`;
- `crates/droidless-http/{Cargo.toml,src/hosts.rs}`, `crates/droidless-testkit/Cargo.toml`;
- `crates/droidless-artifact/proto/{NOTICE,SOURCES.txt}`, `crates/droidless-build/shell/SOURCES.txt`;
- `scripts/{github-settings.sh,check-doc-links.py,check-image-sdk-free.sh,gen-api-check.sh}`;
- `docs/{README,architecture,cloud,credentials,security,systems,config,secrets,setup}.md`, `AGENTS.md`,
  `README.md`, `CHANGELOG.md`, `CONTRIBUTING.md`, `SECURITY.md`;
- prior art, read only: bucketkeep's `nightly.yml` and `nightly-state.yml`, xless's `release.yml`.

Present and matching:
- **D14's readers.** `versions.rs:10` reads `include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../versions.env"))`;
  `versions_test.rs:55,236` read the same path; `ci.yml:268` sources `$GITHUB_WORKSPACE/versions.env`;
  `AGENTS.md:60`; `docs/{release,setup,docker,cargo,react-native,architecture}.md`; spec L612. No
  other reader (`git grep`). `cargo package -p droidless-core --locked --allow-dirty` fails today with
  `couldn't read …/target/package/droidless-core-0.0.0/../../versions.env`, as Step 1 expects.
  `droidless-core` has no workspace dependency today, and `droidless-sys` packages alone
  (`cargo package -p droidless-sys` verified).
- **D15.** `Wanted::Github { repository }` (`lib.rs:46`), built in `commands/cloud.rs:53–57`;
  `condition()`, `principal()`, `check_serves()` and `DRIFT_FIX` in `federation.rs:51,55,335,314`;
  `BootstrapArgs.github` (`cli.rs:347–348`). clap failures are `[usage] <cause> — run droidless
  --help`, exit 64 (`app.rs:52–56`). No option word in `cli_test.rs`'s forbidden list is hit by
  `--github-repository-id`.
- **D17.** `fs::rename` at `fs.rs:322` checks `exists(to)` then calls `std::fs::rename`;
  `use std::fs::{self as sys, …}` (`fs.rs:5`) — `sys` there is `std::fs`, not droidless-sys. libc
  0.2.191 has `renamex_np`, `RENAME_EXCL` (apple) and `SYS_renameat2` (musl x86_64 316, aarch64 276);
  `windows-sys` already has `Win32_Storage_FileSystem`. `process::Command` is allowed only in
  `process.rs` and `droidless-sys/**`, tests included (`lanekeep.json`).
- **D6.** `DROIDLESS_TEST_ENDPOINT` appears in non-test code only under `#[cfg(feature =
  "test-endpoint")]` (`hosts.rs:55–80,119–133`) and in comments; `NO_SECRET_STORE` (`env.rs:10`) is
  read in every build. D6(a)'s `cargo tree … -e features -i droidless-http --target
  x86_64-unknown-linux-musl --locked` prints no `test-endpoint` today; it does walk dev-dependency
  edges (testkit enables droidless-http's `testing`).
- **D7.** A dry walk of `cargo metadata --filter-platform` from `droidless-cli` over `kind: null`
  edges finds 133–136 crates per target; only `linux-keyutils 0.2.5` ships no licence file (both
  musl targets). `webpki-roots 1.0.12` (CDLA-Permissive-2.0) ships `LICENSE`. rust-lang/rust tag
  `1.100.1` exists with `LICENSE-MIT`, `LICENSE-APACHE`, `COPYRIGHT`; Rust 1.100.1's `musl.sh` pins
  `musl-1.2.5`. `proto/NOTICE`, `proto/SOURCES.txt`, `shell/SOURCES.txt` exist.
- **D2, D3.** `cliff.toml`: `initial_tag = "v0.1.0"`, `breaking_always_bump_major = false`,
  `features_always_bump_minor = true`, `tag_pattern = "v[0-9]+\.[0-9]+\.[0-9]+$"`. No `v*` tag on
  `origin` and no GitHub release exist (`git ls-remote --tags origin`, `gh release list`).
  `github-settings.sh` names the tag ruleset `release tags`, leaves creation open, and says "the
  future nightly.yml workflow" — matching Task 7's comment edit and refusal text.
- **D12, D13.** bucketkeep's `nightly-state.yml` reads the workflow state and enables it only on
  `disabled_inactivity`. xless's `release.yml` uses per-leg matrix outputs (`steps.sum.outputs.<name>`)
  and the `sums<<END` form, as D12 says.
- **Pins.** Each SHA in the Global Constraints resolves to its tag (`gh api
  repos/<repo>/git/ref/tags/<tag>`): checkout v7.0.1 → `3d3c42e5…90b1` (commit); rust-cache v2.9.3 →
  annotated tag `2201cc58…`, dereferenced to commit `d1527c8f…12e0`; install-action v2.90.8 →
  `fe3acb53…e7ca8c`; upload-artifact v7.0.2 → `cf430e03…6cd9`; download-artifact v8.0.2 →
  `9000827c…8333`; attest v4.2.2 → `1e69f48a…69d6`. All six match. The Alpine pin
  `sha256:f59abe65…c71bf` is the multi-arch index digest Docker Hub lists for `alpine:3.24` (amd64
  and arm64/v8 inside). `actions/attest` at that SHA takes `subject-path` (globs) and makes SLSA
  provenance when no predicate is given; `artifact-metadata: write` is needed only with
  `push-to-registry`. `download-artifact` at that SHA takes `pattern` and `merge-multiple`.
- **lanekeep.** `actions-pinned` exempts `./…`; `approved-dependencies` scans every `**/Cargo.toml`
  and `http-confined` every `**/crates/*/Cargo.toml` (the stamp fixture's crates match the latter;
  with no dependencies they pass).

Missing or different (each is a finding below):
- `droidless-core` does not depend on `droidless-sys`; `docs/architecture.md:21` says neither
  depends on another droidless crate; `cargo package -p a` fails when `a` has a path dependency on an
  unpublished workspace crate, and `cargo package -p b -p a` passes (cargo 1.100.1, scratch
  workspace) (finding 1).
- `cargo update --workspace --offline` with an empty `CARGO_HOME` fails `no matching package named
  … found` (scratch workspace); bucketkeep runs `cargo fetch --locked` first (finding 2).
- `BootstrapArgs` is also `auth service-account create`'s (`cli.rs:293`);
  `auth_test.rs:460–480` asserts `create --github acme/app` without an ID; three fix texts name a bare
  `--github`: `apply.rs:13`, `cloud.rs:166`, `auth.rs:292` (finding 3).
- `scripts/install.sh` and `scripts/install.ps1` do not exist until Tasks 4 and 5 (finding 4).
- `rename_moves_a_directory_when_the_target_is_free` already exists (`fs_test.rs:896`) (finding 13).
- The tree ships `webpki-roots`, not `webpki-root-certs` (finding 16).
- `auth login` is not a command (`registry.rs`); M6 has not landed (finding 12).
- `AGENTS.md:4` and `docs/README.md:3` also say "not released yet" (finding 21).
- `docs/cloud.md:305–310` also warns about another provider added to the pool `droidless`
  (finding 15).

Checked mechanically over the plan text:
- **Test names.** 79 named: 14 Rust (Tasks 0.2, 0.3), 65 shell, Python and PowerShell.
  - The 14 Rust names pass lanekeep `test-naming` (shape, ≤ 90 characters, no banned condition); the
    longest is 72 (`rename_noreplace_is_already_exists_when_the_target_is_a_dangling_symlink`). None
    collides with an existing function; one repeats an existing test's behaviour (finding 13).
  - Five non-Rust names have no `_when_`: `check_refuses_an_archive_with_an_extra_file`,
    `check_refuses_an_archive_whose_version_file_differs` (Task 3), `refuses_an_http_release_base`,
    `refuses_an_unknown_architecture` (Task 4), `plan_refuses_a_first_version_of_one_point_zero`
    (Task 7) (finding 11). The seven PowerShell names use Task 5's declared `Verb_Outcome_WhenCondition`
    form (finding 23).
- **Commit subjects.** All 12 pass `committed --commit-file -`, the longest 81 characters (Task 9).
  A malformed subject was refused (exit 1), so the tool was live.
- **Error texts.** Part 0.2's two drift texts have one ` — ` each; the third ("repository ID <n>") has
  its fix elided as `…` (finding 14). Script failures follow `<script>: <cause>`.
- **Exit codes.** 64 (clap, 0.2), 20 (drift, 0.2), 10 (`[config] … exists`, 0.3) are in the spec's
  table. Scripts: 1 failure, 2 usage, as the Global Constraints say.
- **Dependencies.** No new external crate. One new internal edge is forced by Task 0.3 (finding 1).
- **Baseline.** `lanekeep check --format agent` at `7fc171d`: no violations. `typos` on the plan:
  clean. `shellcheck scripts/*.sh` (the three existing scripts): clean, so Task 6's
  `shellcheck scripts/*.sh` starts green.

Not checkable here (the implementer, CI or the acceptance run settles them):
- whether `MoveFileExW(from, to, 0)` answers `ERROR_ALREADY_EXISTS` (→ `AlreadyExists`) or
  `ERROR_ACCESS_DENIED` when the target is a directory (Task 0.3's directory test on Windows);
- whether `ring` builds with Ubuntu's `musl-gcc` on `ubuntu-24.04-arm`, and the build times (Task 6
  Step 3 records them);
- that the `macos-15-intel` label is served (D12);
- whether GitHub registers `nightly.yml` before `nightly-state.yml`'s first run reads it (finding 24);
- `nightly.yml` itself: `workflow_dispatch` needs the file on the default branch, so it is first
  parsed after the merge (I2);
- every I-criterion after I1.

## Safety constraints

1. **Nothing publishes, tags or attests without the owner.** The only steps that can are in
   `nightly.yml`'s `publish` job (`actions/attest`, `gh release create`, which creates the tag), gated
   by `needs.plan.outputs.publish == 'true'` and needing `package`, which needs `version != ''`.
   `package.yml` is `contents: read` and is called by `ci.yml` and `nightly.yml` only. No workflow has
   a `push: tags` or `release` trigger. What each trigger does on the first run after the merge:
   - `ci.yml` (`push` to `main`): every existing job, plus `package` (five builds at `0.0.0-dev`,
     sums, installs on every leg; artifacts kept 3 days) and `scripts`. Read-only token; nothing
     outward.
   - `nightly-state.yml` (`push` to `main`): reads `actions/workflows/nightly.yml`; the state is
     `active`, so it does nothing (finding 24 for a 404 race).
   - `nightly.yml` `schedule` (next 03:00 UTC): `plan` runs `release-plan.sh` with `EVENT=schedule`,
     empty `FIRST_VERSION` and `PUBLISH`; with no `v*` tag it prints `version=` and `publish=false`
     (`plan_is_empty_when_no_tag_exists_on_a_schedule`); `package` and `publish` are skipped.
   - `nightly.yml` `workflow_dispatch` with defaults (`publish: false`): the dry run. With
     `first_version=0.1.0` (I2): `plan` prints `version=0.1.0`, `publish=false`; `package` builds and
     installs; `publish` is skipped — no attestation, tag or release. Without `first_version` and no
     tag, the plan text does not say what is printed (finding 19); either way `publish=false`.
   - A dispatch from a branch other than `main`: `plan` is skipped (`if: github.ref ==
     'refs/heads/main'`), so everything is.
   - Only `workflow_dispatch` with `publish: true` (I5, the owner's) or a schedule after a `v*` tag
     with a GitHub release exists can publish — the spec's nightly, switched on by the owner's first
     release.
2. **Pins.** All six SHAs resolve to their stated tags (above); the local `./.github/workflows/package.yml`
   is exempt by the rule; the Alpine image is pinned by its index digest. Pass.
3. **No step sets repository settings, secrets or variables.** None does. Task 7 edits only comments
   of `github-settings.sh`, which no task runs. `nightly-state.yml`'s `gh workflow enable` changes a
   workflow's enabled state (not a setting, secret or variable), only on `disabled_inactivity`, as
   the spec's file list and bucketkeep do. Pass, with that note.
4. **Install scripts never delete user data.** `install.sh` owns three paths only (D9) and its tests
   cover the vault and the SDK. `install.ps1 -Uninstall` "removes the program directory" — with
   `-Prefix` that is whatever the user named (finding 6). Fails as written.
5. **No test reaches the network.** Script tests use fixtures, stubs (`gh`, `git-cliff`, `sysctl`,
   `id`) and `file://`; `stamp-version`'s tests run `cargo update --offline` on a dependency-free
   fixture; the licence tests read `--metadata`. Task 2's fetch of four licence texts is an
   implementer step, not a test. Pass.
6. **`unsafe` only in droidless-sys.** Each `rename_noreplace` is in droidless-sys under
   `// SAFETY:`; `fs::rename` calls the safe function. Pass — but the call itself needs a new crate
   edge (finding 1).

## 1. Pairs of tasks that share a file or an interface

| Pair | Shared: produced vs consumed | Agree? |
|---|---|---|
| 0.1 ↔ 0.3 | `crates/droidless-core/Cargo.toml` and hygiene: 0.1's `cargo package -p droidless-core --locked` ("core has no workspace dependency, so it packages alone") vs 0.3's `fs::rename` calling `droidless_sys::rename_noreplace` | No: the call needs `droidless-sys` in core's dependencies, and core then no longer packages alone (finding 1) |
| 0.1 ↔ 6 | `justfile` `check`: 0.1 adds `package-check` "in `check`"; 6 says `check` "gains `test-scripts` and `package-check` (Task 0.1)" | Partly: two owners of one line (finding 20) |
| 0.1 ↔ 9 | the new path in `AGENTS.md:60`, `docs/{release,setup,docker,cargo,react-native,architecture}.md`, spec L612 | Yes; the list equals `git grep`'s |
| 0.2 ↔ M2b `auth service-account create` | `BootstrapArgs` is shared (`cli.rs:293,331`); `--github` gains `requires = "github_repository_id"` | No: `auth_test.rs:460–480` breaks, and the fix texts send users to a refused command (finding 3) |
| 0.2 ↔ 8 | `docs/cloud.md`, `docs/credentials.md`: the option, the quoted fix texts (cloud.md:110,260; credentials.md:138), the "known limit" (cloud.md:303–310) | Partly (findings 3, 15) |
| 0.2 ↔ 9 | `docs/ci.md` (`--github-repository-id`), the spec amendment, I10 | Yes |
| 0.3 ↔ M4 callers of `fs::rename` | signature and error text unchanged | Yes |
| 0.3 ↔ 9 | `docs/architecture.md:17–21`: core and sys "depend on no other droidless crate" | No (finding 1) |
| 1 ↔ 2 | `third-party-licenses.py --target <t> <out-dir>`, called by `build-release.sh` | Yes |
| 1 ↔ 3 | `package-release.sh <os> <arch> <version> <binary> <licences-dir> <out-dir>`; the "not written yet" stop removed | Partly: where the work directory lives against the upload glob `dist/droidless-*` (finding 18) |
| 1 ↔ 4 | `check-release-binary.sh strings` in `verify-release.sh` | Yes |
| 1 ↔ 5 | D6(b) written again in PowerShell (`[IO.File]::ReadAllBytes`) | Yes; same two strings, same polarity |
| 1 ↔ 6 | `build-release.sh` on a fresh runner: `stamp-version.sh` runs `cargo update --workspace --offline` | No: fails with no registry cache (finding 2) |
| 1 ↔ 7 | the version reaches the binary only through `stamp-version.sh`; main stays at `0.0.0` | Yes; D2 states the cost |
| 1 ↔ 8 | `docs/security.md` "The `test-endpoint` feature" ← D6's three checks | Yes |
| 2 ↔ 3 | the licences directory → `share/droidless/licenses/`; `--check`'s "entries are exactly D8's" | Partly: the licences subtree varies per target (finding 26) |
| 2 ↔ 6 | `python3 -I` on the Windows leg's bash | Yes, by the Global Constraint's `python -I` fallback |
| 3 ↔ 4 | `release-assets.sh` copies `scripts/install.sh` | No: it lands in Task 4, after Task 3's test needs it (finding 4) |
| 3 ↔ 5 | `release-assets.sh` copies `scripts/install.ps1` | No: it lands in Task 5, after Task 4's Mac check needs it (finding 4) |
| 3 ↔ 6 | `package-sums.sh one|all|check`, `release-assets.sh <version> <dist>` | Yes |
| 3 ↔ 7 | `publish` re-runs `package-sums.sh check` and `release-assets.sh` from the same sha | Yes |
| 4 ↔ 5 | `install.ps1`'s messages "mirror `install.sh`'s"; D9's warning holds ` — ` | No: a non-ASCII byte breaks Windows PowerShell 5.1 (finding 7) |
| 4 ↔ 6 | `verify-release.sh <version> <dist>`; the Alpine step lays out `/tmp/rel` itself; CI's version is `0.0.0-dev` | Partly: no test of a pre-release as "latest" (finding 25) |
| 4, 5 ↔ 8 | `docs/install.md`, `docs/uninstall.md` describe D9 and D10 | Partly: `-Uninstall`'s reach (finding 6) |
| 5 ↔ 6 | `install.test.ps1` runs only in Task 6's `scripts` job; `verify-release.ps1` on the Windows legs | No: Task 5's tests never run before its commit (finding 9) |
| 6 ↔ 7 | `package.yml` called with `ref`, `outputs.sums` from job `sums` | Partly: the install job's checkout ref is unstated; caller jobs cannot take `timeout-minutes` (finding 18) |
| 6 ↔ existing `ci.yml` | aggregator `needs`; the workflow-level `RUSTFLAGS` does not reach a called workflow | Yes; D4 sets `RUSTFLAGS` in the script |
| 6 ↔ 8 | `CONTRIBUTING.md`: 6 adds tools, 8 removes "not released yet" | Yes; different lines |
| 7 ↔ M1 `github-settings.sh` | ruleset `release tags`, creation open; the comment edit; the refusal text | Yes |
| 7 ↔ 8 | `docs/maintainers.md`; `docs/security.md`'s `gh attestation verify` line | Yes |
| 7 ↔ 9 | I2, I5, I9 against `release-plan.sh`'s outputs | Yes |
| 8 ↔ 9 | `docs/README.md`: 8 adds a "Using droidless" list, 9 regroups | Partly: Task 8's Files omit it (finding 21) |
| 9 ↔ spec | `docs/get-started.md`'s "first run, both ways" | No (finding 12) |

## 2. Each task against itself

| Task | Agrees with itself? |
|---|---|
| 0.1 | Yes. Step 1's failure text is what cargo prints today; L1, L10, L55, L236 are the lines; the sample job's path and comment are at `ci.yml:196,268`. Only the edge 0.3 adds breaks its hygiene step (finding 1). |
| 0.2 | No. Its Files miss `auth.rs` and `auth_test.rs`, whose test breaks, and the fix texts at `apply.rs:13`, `cloud.rs:166`, `auth.rs:292` still name a bare `--github` (finding 3). The File structure row omits `apply.rs`, which Part 0.2's Files list (finding 15). The ID-drift text has no fix, and "or use that repository" does not fit a provider for the same repository (finding 14). |
| 0.3 | No. Its Files omit `crates/droidless-core/Cargo.toml`, which the call needs (finding 1). `rename_moves_a_directory_when_the_target_is_absent` repeats `fs_test.rs:896`; the core junction test cannot run `cmd` from `droidless-core` (lanekeep); the `AlreadyExists` mapping, the point of the change, has no core test (finding 13). |
| 1 | No. Stamping on a fresh runner fails offline (finding 2). D6(a)'s `cargo tree` walks dev edges (finding 17). The tests match the interfaces otherwise. |
| 2 | Mostly. Step 4 names `webpki-root-certs`, which is not in the tree (finding 16). `test_…_when_writing` conditions say nothing (finding 23). |
| 3 | No. `assets_write_seven_sums_and_both_installers_when_dist_is_complete` needs two installers no task has written yet (finding 4). Two names lack `_when_` (finding 11). `--check`'s exact list cannot be fixed for the licences subtree (finding 26). |
| 4 | No. `keeps_the_vault_when_the_install_fails_after_the_swap` fails before the swap (D9's order copies into `bin/` first) and cannot fail at all as root (finding 5). Step 4's Mac check runs `release-assets.sh`, which needs `install.ps1` (finding 4). Two names lack `_when_` (finding 11). |
| 5 | No. `-Uninstall` may remove a directory holding user data (finding 6). Mirrored messages and the test's `ä` break Windows PowerShell 5.1 unless the files are ASCII (finding 7). The registry cases change a developer's real `Path` (finding 8). Its tests first run in Task 6 (finding 9). |
| 6 | Mostly. The caller job `package` cannot take the Global Constraints' `timeout-minutes`; the install checkout's ref; `apt-get update`; `dash` is not in the tool list; "eight legs" against steps (finding 18). |
| 7 | No. The `publish` job runs `git cliff` but installs no git-cliff, and names no `GH_TOKEN` (finding 10). No tag and no `first_version` on a dispatch is undefined; `prev` is printed and never read (finding 19). One name lacks `_when_` (finding 11). |
| 8 | Mostly. Step 1 edits `docs/README.md`, not in its Files; `AGENTS.md:4` and `docs/README.md:3` keep "not released yet" (finding 21). The cloud docs must keep the pool caveat (finding 15). |
| 9 | No. `get-started` does not give the spec's "with a session" path, and the spec is not amended for it (finding 12). `architecture.md` needs the core → sys edge (finding 1). |

## 3. Conflicts (task against task, Global Constraints, spec, ledger or code)

- **Task against task:** 0.3 against 0.1 (1); 3 against 4 and 5 (4); 5 against 6 (9); 0.1 and 6 on one
  `justfile` line (20).
- **Task against the code it relies on:** the shared `BootstrapArgs` (3); an offline update on an
  empty registry (2); `fs_test.rs:896` and lanekeep's `Command` rule (13); `webpki-roots` (16).
- **Against the Global Constraints:** "No new crate dependency" and D14's "packages alone" (1); test
  names in every language (11, 23); "a `timeout-minutes` on every job" against reusable callers, and
  the CI tool list without `dash` (18); "How every task runs" for Task 5 (9).
- **Against the spec:** "A first run, both ways … with a session, `auth login`" (L714–716) (12);
  "Tests pass as root" (L696) for Task 4's read-only directory (5). D18 moves the Linux and Windows
  screen lock (L533) to "Later" and Task 9 amends the spec, so that one is resolved in the plan.
- **Against the owner's standing instructions:** "never touch the real macOS Keychain from a test" has
  its Windows twin in the registry cases (8).
- **Against the ledger:** none; the plan header's base commit disagrees with ledger L3 (22).

## 4. What a reviewer would treat as a defect

- **Finding 1:** a commit where `just check` and `hygiene` fail, and a crate graph `architecture.md`
  forbids.
- **Finding 2:** every build leg red on the first pull request.
- **Finding 3:** a broken existing test, and three fix texts that lead to exit 64.
- **Finding 4:** a mandated test that cannot pass at its commit.
- **Finding 5:** a Review Focus 1 test that passes without exercising the rollback it names.
- **Finding 6:** an uninstaller that can delete what the user named as a prefix.
- **Finding 7:** an installer that does not parse on Windows PowerShell 5.1.
- **Finding 8:** a test that rewrites a developer's real `Path`.
- **Finding 10:** a first release that attests eight assets, then fails before the release.

Nothing the plan mandates puts a secret on argv, publishes without the owner, or reaches the network
from a test.

## Proposed rulings

Severity counts: **1 plan-breaking, 11 must-amend, 15 minor** (findings 13–27).

1. **Plan-breaking.** D14 (L68), D17 (L71), Global Constraints (L92), Task 0.1 Step 4 (L183), Task 0.3
   Files (L219–220), I1 (L610–611).
   - **What is wrong:** `droidless_core::fs::rename` can call `droidless_sys::rename_noreplace` only if
     `droidless-core` depends on `droidless-sys`, which it does not (`crates/droidless-core/Cargo.toml`),
     and `docs/architecture.md:21` says neither depends on another droidless crate. With that edge,
     `cargo package -p droidless-core --locked` fails: cargo resolves `droidless-sys 0.0.0` from
     crates.io (`no matching package named … found`; reproduced with cargo 1.100.1 on a scratch
     workspace). So Task 0.3's commit fails `just check` (`package-check`) and CI's `hygiene`, which
     Task 0.1 just made strict, and the plan gives no way out that keeps D14 and D17 both.
   - **The other routes do not hold:** `unsafe` cannot move into core (golden rule 4), and a rename in
     each caller would leave `fs::rename` racy.

   Ruling: `droidless-core` gains `droidless-sys = { workspace = true }`, an internal edge (no external
   crate, so "no new crate dependency" holds). Packaging checks the two together: `cargo package -p
   droidless-sys -p droidless-core --locked` (cargo 1.100.1 packages them through its temporary local
   registry; verified on a scratch workspace, and droidless-sys packages alone today). `docs/architecture.md`
   shows `droidless-core → droidless-sys`, and its L21 reads "`droidless-sys` depends on no other
   droidless crate; `droidless-core` depends only on `droidless-sys`" — the no-clobber rename needs
   an OS call, which only droidless-sys may make — cost: core gains `libc`/`windows-sys` through sys.

   Plan text:
   - D14: "core has no workspace dependency, so it packages alone" → "core's only workspace dependency
     is `droidless-sys` (D17), so the two are packaged together".
   - Task 0.1 Step 1 and Step 4, Task 6's `justfile` bullet, I1: `cargo package -p droidless-sys -p
     droidless-core --locked` (`--allow-dirty` in the recipe).
   - Task 0.3 Files add `crates/droidless-core/Cargo.toml`; Task 9's Files add the
     `docs/architecture.md` graph and L21.
2. **Must-amend.** Task 1 Interfaces (L250–256, L268–278), D2 (L56).
   - **What is wrong:** `stamp-version.sh` runs `cargo update --workspace --offline`. On a runner with
     no registry cache (every pull request until `main` saves one; `save-if` is main only) it fails
     `no matching package named … found` (reproduced with an empty `CARGO_HOME`). bucketkeep runs
     `cargo fetch --locked` before the same command. The fixture test cannot see this: the fixture has
     no external dependency.

   Ruling: `build-release.sh` runs `cargo fetch --locked` (no `--target`, so every platform's crates
   are fetched) before `stamp-version.sh`; `stamp-version.sh` stays offline — bucketkeep's order —
   cost: one fetch per leg, cached by rust-cache.

   Plan text: Task 1's `build-release.sh` order: "`cargo fetch --locked`; `stamp-version.sh <version>`
   unless …". `stamp-version.sh`'s description adds "(needs the registry fetched; `build-release.sh`
   fetches first)".
3. **Must-amend.** Part 0.2 Files (L188–190), Interfaces CLI (L196), D15 (L69).
   - **What is wrong:** `BootstrapArgs` is also `auth service-account create`'s (`cli.rs:293`). With
     `--github` requiring `--github-repository-id`, `auth_test.rs:460–480` (`create --github acme/app`,
     expecting `[usage] a workload identity has no key to store — use droidless cloud bootstrap
     --github`) gets clap's error instead. Three fix texts then send users to a command clap refuses:
     `apply.rs:13` ("use --github <owner/repo> for workload identity instead"), `cloud.rs:166` ("or use
     droidless cloud bootstrap --github"), `auth.rs:292` ("use droidless cloud bootstrap --github").
     Neither `auth.rs` nor `auth_test.rs` is in the Files.

   Ruling: the three fixes name both options — `--github <OWNER/REPO> --github-repository-id <ID>` —
   and `auth_test.rs`'s test passes `--github-repository-id 123456` and asserts the new text; the
   `apply_test.rs:263,294` and `cloud_test.rs:500` assertions follow — a fix must work when followed —
   cost: none.

   Plan text: Part 0.2 Files add `crates/droidless-cli/src/commands/{auth,auth_test}.rs`,
   `commands/cloud_test.rs`, `crates/droidless-cloud/src/apply_test.rs`. Rules add: "The fixes at
   `apply.rs:13`, `cloud.rs:166` and `auth.rs:292` read `… --github <OWNER/REPO>
   --github-repository-id <ID>`." Task 8's `cloud.md`/`credentials.md` bullet adds "and the fix texts
   they quote".
4. **Must-amend.** Task 3 Interfaces (L351–353) and test (L364), Task 4 Step 4 (L417).
   - **What is wrong:** `release-assets.sh` copies `scripts/install.sh` and `scripts/install.ps1`. At
     Task 3's commit neither exists, so `assets_write_seven_sums_and_both_installers_when_dist_is_complete`
     cannot pass, and at Task 4's Step 4 `install.ps1` does not exist yet, so the Mac check fails.

   Ruling: `release-assets.sh <version> <dist> [<installers-dir>]`, the directory defaulting to the
   script's own (`scripts/`). Task 3's tests pass a fixture directory with two stub installers; Task 4's
   Mac check passes a directory holding the real `install.sh` and a one-line placeholder `install.ps1`.
   The workflows call it without the argument — each task's commit is testable on its own — cost: one
   optional argument.

   Plan text: Task 3's interface line as above; its test adds "(installers from a fixture directory)";
   Task 4 Step 4 adds "with an installers directory holding `scripts/install.sh` and a placeholder
   `install.ps1`".
5. **Must-amend.** Task 4 test (L406), Review Focus 1 (L132–136).
   - **What is wrong:** D9's order copies the binary to `<prefix>/bin/.droidless.new.<pid>` before
     moving `VERSION` and `licenses/`. A read-only `bin/` therefore fails that copy, before the swap,
     so `keeps_the_vault_when_the_install_fails_after_the_swap` passes without exercising the
     rollback. As root a read-only directory refuses nothing, and the spec says tests pass as root
     (L696).

   Ruling: the test puts a stub `mv` first on its tool `PATH` that fails only when its last argument is
   `<prefix>/bin/droidless`, and passes every other call to the real `mv`; the assertions stay (old
   `VERSION` and `licenses/` back, the vault intact, no `.droidless-install.*` or `.droidless.new.*`
   left, exit 1) — the failure then happens at the final rename, as root or not — cost: none.

   Plan text: replace "a read-only `bin/` makes the final rename fail" with "a stub `mv` fails the
   final rename onto `<prefix>/bin/droidless`".
6. **Must-amend.** D10 (L64), Task 5 Interfaces (L425–426) and test (L446), Review Focus 1.
   - **What is wrong:** `-Uninstall` "removes the program directory". With the default prefix that is
     `%LOCALAPPDATA%\Programs\droidless\`. With `-Prefix` or `DROIDLESS_PREFIX` it is whatever the user
     named — `%LOCALAPPDATA%`, `%USERPROFILE%`, or `%LOCALAPPDATA%\droidless`, which holds the vault.
     Safety: install scripts never delete user data.

   Ruling: `install.ps1` owns exactly what `install.sh` owns: `<prefix>\bin\droidless.exe`,
   `<prefix>\share\droidless\VERSION`, `<prefix>\share\droidless\licenses\`. `-Uninstall` removes those
   three, then each of `share\droidless`, `share`, `bin` and `<prefix>` only if left empty, and the
   `Path` entry. It refuses a prefix that is, or lies inside, `%LOCALAPPDATA%\droidless` or
   `%APPDATA%\droidless` (`install.ps1: <prefix> is droidless's data directory — choose another
   prefix`) — D9's ownership rule, the same on both systems — cost: a user's own files in a custom
   prefix stay.

   Plan text: D10, "removes the program directory and its `Path` entry only" → "removes the three
   paths it owns, then directories left empty, and its `Path` entry". Task 5 adds
   `Uninstall_KeepsOtherFiles_WhenThePrefixHoldsThem` (a custom prefix with `notes.txt` and
   `bin\other.exe`: both remain) and `Install_Refuses_WhenThePrefixIsTheDataDirectory`.
7. **Must-amend.** Task 5 Interfaces (L427–429), test (L445), D9's warning (L380).
   - **What is wrong:** Windows PowerShell 5.1 reads a `.ps1` without a BOM in the system code page.
     A UTF-8 em dash (`E2 80 94`) becomes `â€”`, and `0x94` in Windows-1252 is `”`, which PowerShell
     takes as a closing quote: a string holding ` — ` ends early and the file fails to parse.
     `install.ps1`'s messages "mirror `install.sh`'s", whose warning holds ` — `; the test's
     `Prog ram ä` is the same hazard.

   Ruling: every `.ps1` under `scripts/` is pure ASCII. A non-ASCII character in a message or a path
   is built at run time (`[char]0x2014`, `[char]0x00E4`). The `scripts` job checks it: `LC_ALL=C grep
   -nP '[^\x00-\x7F]' scripts/*.ps1 scripts/tests/*.ps1` must find nothing — one rule holds for 5.1,
   7, `-File` and `irm | iex` alike — cost: none.

   Plan text: D10 adds "ASCII only (5.1 reads a BOM-less file as ANSI)"; Task 5's interface adds the
   same; Task 6's `scripts` job adds the grep on Linux.
8. **Must-amend.** Task 5 test text (L435–437), Steps (L452).
   - **What is wrong:** the registry cases save, change and restore the real
     `HKCU\Environment\Path`. On CI that is a throwaway runner. On a Windows developer machine a failed
     or killed run leaves the user's `Path` changed. The owner's rule keeps tests off the real
     Keychain, and the system-store tests are opt-in (`DROIDLESS_TEST_SYSTEM_STORE`).

   Ruling: the registry cases run only when `DROIDLESS_TEST_REAL_PATH=1`, which the `scripts` job's
   Windows legs set. Otherwise they print `skip <name>: set DROIDLESS_TEST_REAL_PATH=1 to change this
   user's Path` — the system-store pattern — cost: none.

   Plan text: Task 5's test paragraph adds the gate; Task 6's Windows `scripts` steps set
   `DROIDLESS_TEST_REAL_PATH: '1'`.
9. **Must-amend.** Task 5 Steps (L452), Task 6 Files and Rules (L457–460, L483–490), Global
   Constraints L90–91.
   - **What is wrong:** "How every task runs" is "tests first and failing; implement; the named tests
     pass". Task 5's tests run only in Task 6's `scripts` job, `pwsh` is not on the Mac, and pushing
     the branch runs no `ci.yml` (it triggers on pull requests and `main`). So Task 5 is committed with
     no test ever run, red or green.

   Ruling: the `scripts` job and `just test-scripts` move into Task 1, where the first script test
   lands; Task 1 adds `scripts` to the aggregator's `needs`. Task 5 adds the job's Windows legs.
   Task 6 adds only `package`. From Task 1 on, each task's red and green are also seen on CI with
   `gh workflow run ci.yml --ref m10/distribution` (`ci.yml` has `workflow_dispatch`; read-only;
   publishes nothing). Task 5's Step 2 and Step 4 run that and record the Windows legs' result — a
   task is checked when it is written — cost: the branch is pushed from Task 1 on.

   Plan text: move the `scripts` and `justfile` bullets from Task 6 to Task 1 (Linux and macOS legs)
   and Task 5 (Windows legs). Task 5's Steps: "Step 2: push, `gh workflow run ci.yml --ref
   m10/distribution` → the Windows `scripts` legs FAIL; Step 4: → PASS on `powershell` and `pwsh`".
10. **Must-amend.** Task 7 Rules (L525–531), D11 (L65).
    - **What is wrong:** the `publish` job runs `git cliff --tag "v$VERSION" --unreleased --strip all`,
      but only `plan` installs git-cliff, and jobs do not share a runner. It also calls `gh` without a
      stated `GH_TOKEN`. On I5 the job would attest all eight assets, then fail before `gh release
      create`.

    Ruling: `publish` runs on `ubuntu-24.04` with `env: GH_TOKEN: ${{ github.token }}`, `GH_REPO:
    ${{ github.repository }}`, `VERSION`, `SHA` (from `needs.plan.outputs`). It installs
    `git-cliff@2.14.2` with the pinned install-action, and writes `notes.md` before `actions/attest`,
    so every step that can fail without side effects runs before the first one with them — cost: none.

    Plan text: Task 7's `publish` bullet: "checkout the sha (`fetch-depth: 0`, `fetch-tags: true`,
    `persist-credentials: false`); install-action `git-cliff@2.14.2`; `notes.md`; download; check;
    assets; attest; verify; `gh release create`", with the env above.
11. **Must-amend.** Tests at L360–361 (Task 3), L402, L414 (Task 4), L541 (Task 7); Global Constraints
    L122–124.
    - **What is wrong:** "Test names read `outcome_when_condition` in every language". Five names have
      no `_when_`.

    Ruling: rename — the Global Constraint binds every language — cost: none.
    - `check_refuses_an_extra_file_when_the_archive_holds_one`;
    - `check_refuses_the_archive_when_its_version_file_differs`;
    - `refuses_the_release_base_when_it_is_http`;
    - `refuses_the_architecture_when_uname_reports_riscv64`;
    - `plan_refuses_the_first_version_when_it_is_one_point_zero`.
12. **Must-amend.** Task 9 Files (L578–580), spec L714–716.
    - **What is wrong:** the spec binds `docs/get-started.md` to "both ways: with a session, `auth
      login` then `auth service-account create`; without one, the Cloud and Console steps by hand,
      then `auth service-account import`". `auth login` does not exist (`registry.rs`; M6 waits on the
      spike). The plan rewrites "both ways" as "by hand or `cloud bootstrap`" without saying it departs
      from the spec, and Task 9's spec amendment omits it.

    Ruling: `get-started` gives the two first runs that exist. One with a Google Cloud login:
    `cloud bootstrap` or `auth service-account create`, then the Play Console invitation by hand. One
    without: the Cloud and Console steps by hand, then `auth service-account import`. It says the
    Console-session path (`auth login`) comes with the web session. Task 9 amends spec L714–716 to
    match, marked "amended by M10" — the spec is binding, so a departure is written into it, not
    around it — cost: none.

    Plan text: Task 9's `get-started` description as above; its spec bullet adds "the first run's two
    ways (L714–716)".
13. **Minor.** Part 0.3 tests (L228–236), Interfaces (L222–226).
    - `rename_moves_a_directory_when_the_target_is_absent` repeats
      `rename_moves_a_directory_when_the_target_is_free` (`fs_test.rs:896`).
    - `rename_refuses_when_the_target_is_a_junction` (core) cannot run `cmd /c mklink /J`:
      `process::Command` is allowed only in `process.rs` and `droidless-sys/**`.
    - No test reaches core's new `AlreadyExists` mapping, which is the fix.
    - `lib.rs:11` has a fourth Unix branch (neither Linux nor macOS) that needs an implementation.

    Ruling:
    - Drop the duplicate.
    - The core junction test makes its junction through the real `ProcessRunner`.
    - The mapping is a private `fn renamed(result: io::Result<()>, to: &Path) -> Result<()>`, tested by
      `rename_reports_the_target_exists_when_the_system_says_already_exists`.
    - Other Unix systems fall back to `std::fs::rename` after core's check, as the Linux fallback does.

    Each rule is enforced where it lives — cost: none.
14. **Minor.** Part 0.2 Rules (L198–203).
    - The ID-mismatch text ends in `— …`.
    - `DRIFT_FIX` ("or use that repository") does not fit a provider for the same repository.
    - `other` is parsed by stripping one prefix and one quote (`federation.rs:371–374`), which prints
      `acme/x" && assertion.repository_id == "5` for the new form.

    Ruling:
    - Same repository, name only or another ID: `[account] the provider github trusts <repo> by name
      only` / `… trusts <repo> with repository ID <n>, not <id>`, both with the fix `delete the
      provider github in the Cloud console, then run this again`.
    - Another repository: `already serves <other>`, with `<other>` the text between the first pair of
      quotes, and `DRIFT_FIX`.

    One ` — ` each, and each fix is the action that works — cost: none.
15. **Minor.** File structure row 0.2 (L156) vs Part 0.2 Files (L188); Task 8 (L558–559).
    - The row omits `apply.rs`.
    - `docs/cloud.md:305–310`'s "known limit" also warns that another provider added to the pool
      `droidless` would inherit the grant. D15 leaves the principal (`attribute.repository/<repo>`)
      as it is, so that remains true.

    Ruling: the row adds `apply.rs` and finding 3's files. Task 8 replaces the section with what the
    condition pins and keeps the sentence "keep the pool to droidless's provider" — the docs say what
    is still true — cost: none.
16. **Minor.** Task 2 Step 4 (L331), Files (L303–304).
    - The tree ships `webpki-roots 1.0.12` (CDLA-Permissive-2.0), not `webpki-root-certs`.
    - The only crate with no licence file is `linux-keyutils 0.2.5`, on both musl targets.
    - Fixture package directories with a `Cargo.toml` would be scanned by lanekeep's
      `approved-dependencies`.

    Ruling: Step 4 reads `webpki-roots`. `SOURCES.tsv` expects one crate row today
    (`linux-keyutils`). The licence fixtures hold licence files and no `Cargo.toml` — the check names
    what is shipped — cost: none.
17. **Minor.** D6 (L60), Task 1 (L272–273).
    - `cargo tree -e features` includes dev-dependency edges, so a dev-only `test-endpoint` would
      refuse a release that does not contain it.
    - D6 says the strings check runs on the installed binary "in every install leg", but the Alpine
      steps check only `--version`.
    - The Windows check is a byte search, not an import table read.

    Ruling:
    - `-e normal,build,features`, which is what a release build resolves.
    - The Alpine step also runs `grep -c DROIDLESS_TEST_ENDPOINT` on the installed binary, expecting 0.
    - The byte search stays; a false positive fails loudly, which is the safe side.

    Each check matches what ships — cost: none.
18. **Minor.** Task 6 Rules (L462–490), Global Constraints (L108–111, L93–94), D12 (L66).
    - A job that `uses:` a reusable workflow cannot take `timeout-minutes`; a literal reading of the
      constraint makes `ci.yml`/`nightly.yml` invalid.
    - The `install` job's checkout states no `ref`.
    - `build-release.sh`'s work directory is unstated, and the upload glob `dist/droidless-*` would
      catch a staging directory of that name.
    - `apt-get install` without `apt-get update`.
    - `dash` is installed but not in the tool list.
    - D12 counts eight legs, but the Rules make the Alpine and second-shell runs steps.
    - On the PowerShell legs, `package-sums.sh` and `release-assets.sh` need `shell: bash`.

    Ruling:
    - The constraint reads "every job that runs steps"; the called jobs carry the timeouts.
    - The install job checks out `ref: ${{ inputs.ref }}`.
    - `build-release.sh` works in `target/release-work/<target>/`, and `<out-dir>` holds only the
      archive.
    - The `scripts` job runs `sudo apt-get update` first.
    - The tool list adds `dash` (apt).
    - D12's matrix is six legs (linux ×2, macOS ×2, windows ×2, by `shell`), each Linux leg also
      installing in Alpine.
    - Bash steps say `shell: bash`.

    The workflow is valid as written — cost: none.
19. **Minor.** Task 7 Interfaces (L504–514), D3 (L57).
    - With no `v*` tag and no `first_version`, a dispatch's output is unstated: git-cliff's
      `initial_tag` would give `0.1.0`.
    - `prev` is printed and never read.
    - `nightly.yml` cannot be dispatched before it is on `main`.

    Ruling:
    - No tag and no `first_version`: `version=`, `publish=false`, `::notice::no v* tag: the first
      release is dispatched with first_version`, for both events, tested by
      `plan_is_empty_when_dispatched_without_a_first_version_and_no_tag`.
    - `prev` goes (Task 7 prints three lines).
    - Task 7's Step 4 notes that I2 is the first parse.

    The first version is always the owner's explicit value — cost: none.
20. **Minor.** Task 0.1 Files (L177–178), Task 6 `justfile` (L488–490). Both add `package-check` to
    `check`. Ruling: Task 0.1 adds it; Task 6 (or Task 1, per finding 9) adds only `test-scripts` — one
    owner per line — cost: none.
21. **Minor.** Task 8 Files and Step 1 (L554–573), D19 (L73).
    - Step 1 edits `docs/README.md`, which is not in Task 8's Files.
    - `AGENTS.md:4` ("It is not released yet") and `docs/README.md:3` are not in D19's list.

    Ruling: Task 8's Files add `docs/README.md` (the list). D19's list adds `AGENTS.md:4`, worded "the
    first release waits on the maintainer", and Task 9's regrouped `docs/README.md` drops L3 — the
    pages agree on the release state — cost: none.
22. **Minor.** Plan header (L32). "cut from `main` at `1ada5b3`": `main` is at `c14d362` (ledger L3);
    `1ada5b3` is the branch's first commit. Ruling: "cut from `main` at `c14d362`" — cost: none.
23. **Minor.** Task 5 (L449–450), Task 2 tests (L325, L327), Global Constraints L122.
    - The PowerShell form `Verb_Outcome_WhenCondition` is an exception the Global Constraints do not
      list.
    - `test_…_when_writing` names the act, not the situation (lanekeep's banned-stem idea).

    Ruling: the Global Constraint adds "PowerShell: `Verb_Outcome_WhenCondition`". The two Python
    names become `test_adds_the_proto_notice_and_the_gradle_shell_when_any_target_is_given` and
    `test_index_lists_every_component_when_a_crate_is_vendored` — the exception is written down —
    cost: none.
24. **Minor.** D13 (L67), Task 7 (L532).
    - `nightly-state.yml` runs on the merge's push and calls `gh api
      repos/<repo>/actions/workflows/nightly.yml`. If GitHub has not registered the new file yet, the
      call fails with 404 and the job is red on `main` (nothing outward).
    - Its `gh workflow enable` is a workflow-state change, which the safety rule does not count as a
      setting.

    Ruling: a 404 is a `::notice::nightly.yml is not registered yet` and exit 0. `maintainers.md`
    says what the job may change and when — bucketkeep's job, made quiet on its first run — cost:
    none.
25. **Minor.** D9 (L63), Task 4 tests (L397–415).
    - wget has no `--proto` (GNU's `--https-only` exists; busybox's does not).
    - The always-run cleanup must not run `rm -rf` on an empty or unset path.
    - `stat`'s flags differ between macOS and Linux, so the owner check needs both.
    - CI installs a pre-release `0.0.0-dev` as "latest", which no test covers.

    Ruling:
    - GNU wget gets `--https-only`, and busybox wget is refused for an `https://` base. (Alpine's leg
      uses `file://`.)
    - Cleanup removes only a path `mktemp` returned and checked non-empty.
    - Owner check: `stat -f %u` on Darwin, `stat -c %u` otherwise.
    - Add `installs_the_latest_when_it_is_a_pre_release`.

    What CI relies on is tested — cost: none.
26. **Minor.** Task 3 Interfaces (L343–346), test (L357).
    - `--check`'s "entries are exactly D8's" cannot be a fixed list: `share/droidless/licenses/`
      differs per target.
    - `tar -tzvf` prints owners differently in GNU tar and bsdtar.

    Ruling: `--check` requires D8's fixed entries plus a `licenses/README.md`, and allows anything
    else only under `share/droidless/licenses/`. Ownership and modes are read with `python3 -I`'s
    `tarfile` on every system — one reading on Linux, macOS and Git Bash — cost: none.
27. **Minor.** Task 5 Interfaces (L430–433). `verify-release.ps1` installs into fresh prefixes with
    `install.ps1`, which adds each to the user's `Path`. A maintainer running it on a real machine
    keeps stale entries. Ruling: `verify-release.ps1` runs `-Uninstall` for each prefix it installed,
    in a `finally` — a release check leaves the machine as it found it — cost: none.
