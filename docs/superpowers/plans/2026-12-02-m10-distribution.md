# droidless Milestone 10 (Distribution) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** droidless is built into five release archives (static musl Linux x86_64 and arm64, macOS
Intel and Apple silicon, a Windows zip) that carry their third-party licence notices, proven free of
the `test-endpoint` feature, installed by `install.sh` and `install.ps1` from a `file://` release on
every system in CI, and published by a nightly that attests every asset; the user docs are complete;
the first release waits on the owner's yes.

**Architecture:** No new crate and no new external crate dependency (one internal edge, `droidless-core` → `droidless-sys`, D17; pre-flight 1). Packaging is hand-written scripts in
`scripts/` (xless's shape, D1), tested by shell, Python and PowerShell tests in `scripts/tests/`. One
reusable workflow, `.github/workflows/package.yml`, builds the five archives and installs them on
six clean runner legs, each Linux leg also in Alpine (pre-flight 18); `ci.yml` calls it on every pull request (version `0.0.0-dev`) and
`nightly.yml` calls it with the planned version before its publish job attests and releases.
`versions.env` moves into `droidless-core` so the crate packages (D14). Two carried fixes touch Rust:
the GitHub trust pins the repository's ID (D15) and `fs::rename` becomes a no-clobber rename (D17).

**Tech Stack:** Rust 1.100.1 (pinned), POSIX `sh` (install.sh), bash 3.2-compatible scripts, Python 3
standard library (`-I`), Windows PowerShell 5.1 and PowerShell 7, GitHub Actions, git-cliff 2.14.2,
`gh`. Ubuntu's `musl-tools` for the C part of `ring` on the musl targets.

**Spec:** [`docs/superpowers/specs/2026-11-30-droidless-design.md`](../specs/2026-11-30-droidless-design.md)
("Goals", "Anti-goals", "Constraints", "Credentials and secrets" for the Keychain after an upgrade,
"Repository" for releases, CI and docs, "Order of work" › Systems and the first run, "Later").
Roadmap: [`2026-11-30-roadmap.md`](2026-11-30-roadmap.md) ("Rules for every milestone", "Milestone
10"). Program: [`program.md`](../program.md) ("Notes for M10", the `repository_id` question,
"Windows against the real account (M10)"). Prior art, read-only: bucketkeep's
`.github/workflows/{nightly,nightly-state,ci}.yml`; xless's `scripts/{install.sh,install.ps1,
package-release.sh,third-party-licenses.sh,verify-release.sh,release-assets.sh,package-sums.sh,
release-tag-check.sh,ci-passed.sh}`, `.github/workflows/release.yml` and `Tests/shell/install.test.sh`.
M10 runs on `m10/distribution`, cut from `main` at `c14d362` (M9's merge; pre-flight 22). Where this
plan and the code disagree about a name or a signature, the code is right unless a step here says
to change it.

## Carried into M10

| Item | Where |
|---|---|
| `versions.env` is read with `include_str!` from outside `droidless-core`, so `cargo package` fails (program.md, Notes for M10; M5 pre-flight N4) | Task 0, part 0.1 (D14) |
| The GitHub trust follows the repository's name, not its ID ("Settle before M10", M2b final review D2) | Task 0, part 0.2 (D15) |
| `fs::rename` checks, then renames: a target that appears in between is replaced; Windows junctions and a rename onto a directory were reasoned, never run (M4 final review, routed to M10) | Task 0, part 0.3 (D17) |
| The third-party notices gain the vendored `.proto` files, `flate2`, and the Gradle shell's `gradlew` and `gradle-wrapper.jar` (Notes for M10) | Task 2 (D7) |
| Dependabot alerts on the samples' npm packages (Notes for M10) | D16; the owner |
| Screen lock on Linux and Windows; the client checking the agent's code signature; M2a's M15 housekeeping (M2a final review, routed to M10) | D18: closed or moved to the spec's "Later" |
| `github-settings.sh` promises that the nightly refuses a hand-pushed `v*` tag (M1 ledger, Task 12) | Task 7 (`release-plan.sh`) |
| Windows against the real account (M3, M4, M5, M9 "not checked") | Acceptance I4 |

## Decisions

Each line is a ruling: what — why — cost if wrong. Sources were read on 2026-12-02.

| # | Ruling |
|---|---|
| D1 | **Hand-written packaging scripts, as in xless; not `cargo-dist`** (settles "Settle first" 1). `dist` generates a `release.yml` that runs when a version tag is pushed ("the tag push is what starts the CI", https://axodotdev.github.io/cargo-dist/book/workspaces/simple-guide.html); the spec's release is bucketkeep's nightly, which verifies the assets first and creates the tag together with the release, so `dist`'s workflow would be a second release path, and every regeneration would rewrite its `uses:` lines, which lanekeep's `actions-pinned` refuses unless they are SHAs. xless's scripts are the house's prior art, already tested against the same problems (sums, rollback, `file://` releases, PowerShell 5.1) — cost: about ten scripts and their tests to maintain. |
| D2 | **How a release is made.** bucketkeep's plan logic (releasable subjects `^(feat|fix|perf|revert)(\(…\))?!?: ` or any `!:`, then `git cliff --bumped-version` over `cliff.toml`, then "ci.yml passed on this commit" through `gh api repos/<repo>/actions/workflows/ci.yml/runs?head_sha=<sha>&event=push&status=success`) with xless's no-commit model: the version is stamped into the build only (`stamp-version.sh`), and `gh release create v<x.y.z> --target <sha>` creates the tag and the release together at the commit CI tested. bucketkeep's release commit cannot work here: `github-settings.sh` sets `can_approve_pull_request_reviews=false` (Actions may not open pull requests) and squash-only merging, and no task may change a setting. The plan refuses when the latest `v*` tag has no GitHub release (xless's `release-tag-check.sh`; the promise in `github-settings.sh`). `build-release.sh` runs `cargo fetch --locked` before stamping, because `stamp-version.sh` updates offline and a fresh runner has no registry cache (pre-flight 2) — cost: the tag's `Cargo.toml` reads `0.0.0`; only the shipped binary says the version. |
| D3 | **The first release is the owner's explicit act; versions stay 0.x.** With no `v*` tag the schedule releases nothing. `nightly.yml`'s `workflow_dispatch` has `first_version` (used only when no `v*` tag exists; must match `^0\.[0-9]+\.[0-9]+$`) and `publish` (boolean, default `false`). A dispatch without `publish: true` is the dry run: plan, build, install on every leg, publish skipped. Publishing happens on a schedule run with a due version, or on a dispatch with `publish: true`. Any computed version with a major above 0 is refused ("Versions stay 0.x until every milestone is accepted", spec). The first release is `first_version: 0.1.0` (`cliff.toml`'s `initial_tag`) with `publish: true`, run by the owner. With no `v*` tag and no `first_version`, a schedule or a dispatch prints `version=` and `publish=false` and a notice that the first release is dispatched with `first_version`: the first version is always the owner's explicit value (pre-flight 19) — cost: none. |
| D4 | **Targets and how each is built** (`build-release.sh`). `x86_64-unknown-linux-musl` on `ubuntu-24.04` and `aarch64-unknown-linux-musl` on `ubuntu-24.04-arm` (native, no cross): `apt-get install musl-tools`, `CC_<target>=musl-gcc` (ring needs a C toolchain for the target, https://github.com/briansmith/ring/blob/main/BUILDING.md), `-C target-feature=+crt-static` passed explicitly (the Rust reference lists only some musl targets as static by default, https://doc.rust-lang.org/reference/linkage.html), checked static with `readelf`. Both macOS targets on `macos-15` (arm64; `x86_64-apple-darwin` cross-compiled with Xcode's clang), the default deployment targets, macOS 10.12 on Intel and 11.0 on Apple silicon (https://doc.rust-lang.org/rustc/platform-support/apple-darwin.html). `x86_64-pc-windows-msvc` on `windows-2025` with `+crt-static`, so the program needs no Visual C++ runtime on a clean machine (https://doc.rust-lang.org/reference/linkage.html#static-and-dynamic-c-runtimes); Windows 10 or later, Server 2016 or later (https://doc.rust-lang.org/rustc/platform-support.html). No Windows ARM64 build: `install.ps1` installs the x64 program there on Windows 11 (build 22000 or later), which runs it under emulation. `RUSTFLAGS` is always `-D warnings` plus the target's flags, since an environment `RUSTFLAGS` overrides `[target] rustflags` — cost: a C dependency that needs more than `musl-gcc` fails the Linux legs, which CI shows on the pull request that adds it. |
| D5 | **No signing identity.** macOS: Apple silicon runs only signed code, and an ad hoc signature suffices; tools that edit a binary after linking (strip) do not re-sign it (https://reviews.llvm.org/D97994, https://developer.apple.com/forums/thread/673057). So `build-release.sh` signs every macOS binary after the build, `codesign --force --sign - --identifier droidless --options runtime`, and `check-release-binary.sh` runs `codesign --verify --strict`. The Keychain keeps asking after each upgrade until a Developer ID exists (spec, Credentials; "Later"). `curl` sets no quarantine attribute, so `install.sh` needs no `xattr`; a tarball downloaded by a browser does, and `docs/install.md` says so. Windows: unsigned; a zip downloaded by a browser carries the Mark of the Web (the `Zone.Identifier` stream, https://learn.microsoft.com/powershell/module/microsoft.powershell.utility/unblock-file) and `docs/install.md` gives `Unblock-File`; `install.ps1` downloads with `Invoke-WebRequest`. What vouches for an asset is `SHA256SUMS` and its attestation (D11) — cost: SmartScreen or Gatekeeper may warn a user who bypasses the installers. |
| D6 | **How a release proves it has no `test-endpoint` feature** (settles "Settle first" 4). Three checks, each in every build leg, the second also on the installed binary in every install leg (on the Alpine legs by a `grep -c` that must print 0; pre-flight 17): (a) `build-release.sh` builds `cargo build --release --locked -p droidless-cli --target <t>` with no `--features` and no `--all-features`, and first refuses when `cargo tree -p droidless-cli -e normal,build,features -i droidless-http --target <t> --locked` (the edges a release build resolves; `-e features` alone walks dev-dependency edges and would refuse a release that does not contain the feature; pre-flight 17) mentions `test-endpoint`; (b) `check-release-binary.sh strings <binary>` fails when the bytes hold `DROIDLESS_TEST_ENDPOINT`, and also fails when they do **not** hold `DROIDLESS_NO_SECRET_STORE` (`env.rs`'s `NO_SECRET_STORE`, read in every build), so a search that cannot see the binary's strings never passes; (c) its self-test (Task 1) feeds it a file holding both strings and one holding neither, which must fail. The feature is `cfg`-gated (`hosts.rs`), so no build without it can hold the name — cost: none. |
| D7 | **Licence notices: `scripts/third-party-licenses.py`, from `cargo metadata`, each crate's own files** (settles "Settle first" 2). For one target: `cargo metadata --format-version 1 --locked --filter-platform <target>`, walk `resolve` from `droidless-cli` through `dep_kinds` whose `kind` is `null` (normal; build and dev dependencies are not shipped), and copy from each non-workspace package's directory every file named `LICEN[CS]E*`, `COPYING*`, `NOTICE*` or `COPYRIGHT*` (any case). A package with none takes its file from `licenses/vendored/` when `licenses/vendored/SOURCES.tsv` lists it (`file`, `component`, `version`, `url`, `sha256`; the sha256 checked before copying); otherwise the script fails naming it. Added always: Rust's standard library (`rust-LICENSE-MIT.txt`, `rust-LICENSE-APACHE.txt`, `rust-COPYRIGHT.txt`, from rust-lang/rust at tag `1.100.1`); `droidless-artifact`'s vendored `.proto` files (`proto/NOTICE`, `proto/SOURCES.txt`, Apache-2.0 text); the Gradle shell (`crates/droidless-build/shell/SOURCES.txt`, Apache-2.0 text); on Linux only, musl's `COPYRIGHT` at v1.2.5 (the musl the Rust targets link, https://doc.rust-lang.org/rustc/platform-support.html). `flate2` comes through the metadata. The samples ship in no archive, so their wrapper jar is not listed. Not `cargo-about`: without ClearlyDefined (network) it falls back to the SPDX text of the declared licence, which drops the copyright line MIT asks to keep — cost: a crate that ships no licence file needs a vendored copy by hand, and the failure says so. |
| D8 | **Archives and assets.** `droidless-<version>-<os>-<arch>.tar.gz` for `linux-x86_64`, `linux-arm64`, `macos-x86_64`, `macos-arm64`, and `droidless-<version>-windows-x86_64.zip`. One top directory of the same name holding exactly `bin/droidless` (mode 755; `bin/droidless.exe` in the zip), `LICENSE-MIT`, `LICENSE-APACHE`, `README.md`, `share/droidless/VERSION` (the version and a newline) and `share/droidless/licenses/` (D7, with `README.md` indexing it: crate, version, licence expression, files). Tarballs: owner and group 0, names sorted, `COPYFILE_DISABLE=1` and no macOS metadata. The zip is written by `python3 -I -m zipfile -c` (the Windows runner's bash has no `zip`). A release's assets are the five archives, `SHA256SUMS` (sha256sum's format, sorted by name, the five archives and the two installers) and `install.sh`, `install.ps1` — cost: none. |
| D9 | **`install.sh`** (POSIX sh; dash, busybox ash, macOS sh). Prefix `$HOME/.local` (`--prefix`, `DROIDLESS_PREFIX`); version latest or `DROIDLESS_VERSION` (`x.y.z`, `vx.y.z`, pre-releases); release base `https://github.com/fmsouza/droidless/releases` or `DROIDLESS_RELEASE_BASE`, which must start `https://` (fetched by curl with `--proto '=https' --tlsv1.2`, else by GNU wget with `--https-only`; busybox wget has no such option and is refused for an `https://` base, and Alpine's leg uses `file://`; pre-flight 25) or `file://` (copied with `cp`, so a machine without curl installs a local release); anything else is refused. The latest release is resolved once from its `SHA256SUMS`, then pinned (xless). The archive's sum must match before anything is replaced. **It owns only `<prefix>/bin/droidless`, `<prefix>/share/droidless/VERSION` and `<prefix>/share/droidless/licenses/`**: with the default prefix, `~/.local/share/droidless/` is also droidless's data directory (the vault, a downloaded SDK; `docs/secrets.md`, `docs/config.md`), and nothing else in it is touched. Order: unpack into `<prefix>/share/.droidless-install.XXXXXX`, copy the binary to `<prefix>/bin/.droidless.new.<pid>`, move the old `VERSION` and `licenses/` aside, move the new ones in, rename the binary into place; any failure or signal before the rename puts the old ones back; temporary files are always removed, the cleanup running `rm -rf` only on a path `mktemp` returned and checked non-empty (pre-flight 25). **A `droidless` already on `PATH`** (settles "Settle first" 3): after installing, if `command -v droidless` names another file than `<prefix>/bin/droidless`, it prints a warning naming that file and how to put `<prefix>/bin` first; it never removes, replaces or runs another copy, and exits 0. It never edits a shell profile; when `<prefix>/bin` is not on `PATH` it prints the `export` line and the profile to add it to (xless's wording). On macOS, running as root with a `HOME` another user owns is refused (sudo keeps the person's HOME; the owner is read with `stat -f %u` on Darwin and `stat -c %u` elsewhere; pre-flight 25). A shell under Rosetta reporting `x86_64` on Apple silicon gets the arm64 archive. All code is in `main`, called on the last line, so a truncated `curl | sh` runs nothing — cost: a user who wants an old copy gone removes it by hand, as the warning says. |
| D10 | **`install.ps1`** (Windows PowerShell 5.1 and PowerShell 7; for the user, no administrator). Into `%LOCALAPPDATA%\Programs\droidless\` (`bin\droidless.exe`, `share\droidless\{VERSION,licenses\}`; `-Prefix`/`DROIDLESS_PREFIX`), separate from droidless's data in `%LOCALAPPDATA%\droidless\`, which it never touches. Adds `<prefix>\bin` once to the user's `Path` in `HKCU\Environment` (written as `REG_EXPAND_SZ`, the existing value kept as stored, unexpanded) and to the current session. Refuses an elevated terminal unless `DROIDLESS_ALLOW_ELEVATED=1` (a CI runner's only user is an administrator). Refuses `ConstrainedLanguage`. `-Version`/`DROIDLESS_VERSION`; `-Uninstall`/`DROIDLESS_UNINSTALL=1` removes the three paths it owns (`bin\droidless.exe`, `share\droidless\VERSION`, `share\droidless\licenses\`, as `install.sh` owns its three), then each of `share\droidless`, `share`, `bin` and the prefix only if it is then empty, and its `Path` entry; it never removes a directory that holds anything else, so a custom `-Prefix` that holds the user's files keeps them (pre-flight 6). It refuses a prefix that is, or lies inside, `%LOCALAPPDATA%\droidless` or `%APPDATA%\droidless` (`install.ps1: <prefix> is droidless's data directory — choose another prefix`; pre-flight 6). Sets TLS 1.2 on 5.1. Every `.ps1` is pure ASCII (5.1 reads a BOM-less file as ANSI, where a UTF-8 em dash ends a string early), so a non-ASCII character in a message or a path is built at run time (`[char]0x2014`, `[char]0x00E4`; pre-flight 7). `file://` bases are copied with `Copy-Item` (PowerShell 7's `Invoke-WebRequest` has no `file:` scheme). AMD64, or ARM64 on build 22000 or later; Windows 10 1809 (build 17763) or later. A `droidless.exe` that `Get-Command droidless -All` lists before the installed one is named in a warning (the machine `Path` comes before the user's). Everything is inside `Install-Droidless`, called on the last line — cost: none. |
| D11 | **Build provenance.** `nightly.yml`'s publish job runs `actions/attest` (v4: SLSA build provenance by default when no predicate is given, signed through Sigstore's public-good instance for a public repository, https://github.com/actions/attest) on all eight assets, with `permissions: contents: write, id-token: write, attestations: write` (https://docs.github.com/en/actions/how-tos/secure-your-work/use-artifact-attestations/use-artifact-attestations), then, before `gh release create`, verifies each asset with `gh attestation verify <file> --repo <repo> --signer-workflow <repo>/.github/workflows/nightly.yml` (https://cli.github.com/manual/gh_attestation_verify). The job runs on `ubuntu-24.04` with `GH_TOKEN` and installs git-cliff, and writes `notes.md` before `actions/attest`, so every step that can fail without side effects runs before the first one with them (pre-flight 10). `docs/install.md` gives users the same command — cost: none. |
| D12 | **CI shape.** One reusable workflow, `.github/workflows/package.yml` (`on: workflow_call`, inputs `version`, `ref`; output `sums`), with a `build` matrix (five legs, xless's per-leg outputs: each leg sets only its own output name), a `sums` job (`package-sums.sh all`) and an `install` matrix of six legs (linux ×2, macOS ×2, windows ×2 by `shell`; pre-flight 18): `linux-x86_64` (`ubuntu-24.04`) and `linux-arm64` (`ubuntu-24.04-arm`), each on the runner and again in `alpine:3.24@sha256:f59abe656b692d901e184be3445e084786602108599d2a51d229c0f5a48c71bf` (busybox `sh`, musl, no curl: the `file://` copy path); `macos-arm64` (`macos-15`); `macos-x86_64` (`macos-15-intel`, the last Intel image, supported until about August 2027, https://github.blog/changelog/2025-09-19-github-actions-macos-13-runner-image-is-closing-down/); `windows` (`windows-2025`, once with `shell: powershell`, once with `shell: pwsh`). Every install leg downloads all five archives, refuses any that is not the one its build leg reported (`package-sums.sh check`), assembles the assets (`release-assets.sh`) and installs as a user would (`verify-release.sh`/`.ps1`). `ci.yml` calls it as job `package` with `version: 0.0.0-dev`, which takes no `timeout-minutes` (a job that calls a workflow cannot; the called jobs carry theirs; pre-flight 18); its `scripts` job comes with Task 1 (pre-flight 9); both are in the aggregator's `needs` — cost: about 15 runner minutes more per pull request. |
| D13 | **`nightly-state.yml`** is bucketkeep's, unchanged but for the name in its comment: on every push to `main` it re-enables `nightly.yml` if GitHub disabled it for inactivity (job permission `actions: write`). A 404 from the workflow lookup (GitHub has not registered a new `nightly.yml` yet) is a `::notice::nightly.yml is not registered yet` and exit 0; `docs/maintainers.md` says what the job may change (a workflow's enabled state, only after `disabled_inactivity`) and when (pre-flight 24) — cost: none. |
| D14 | **`versions.env` moves to `crates/droidless-core/versions.env`** (settles the `include_str!` question). `versions.rs` reads `include_str!("../versions.env")`; every other reader is repointed (`ci.yml`'s sample job, `versions_test.rs`, `AGENTS.md`, `docs/{release,setup,docker,cargo,react-native,architecture}.md`, the spec's mention). A build-time copy would be a second file to keep equal. `hygiene` runs `cargo package -p droidless-sys -p droidless-core --locked` (core's only workspace dependency is `droidless-sys`, which D17 adds, so the two are packaged together; pre-flight 1), which fails today. No crate is published to crates.io in M10: the spec ships archives only — cost: maintainers find the pins one directory deeper. |
| D15 | **The GitHub trust pins the repository's ID** (settles the "Settle before M10" question). `cloud bootstrap --github <OWNER/REPO>` now requires `--github-repository-id <ID>` (a number, 1 or more; clap refuses anything else, 64), and the provider's `attributeCondition` becomes `assertion.repository == "<OWNER/REPO>" && assertion.repository_id == "<ID>"` (GitHub's token carries `repository_id`, https://docs.github.com/en/actions/reference/security/oidc; Google: "use the numeric `*_id` fields instead, which are unique and can't be reused", https://docs.cloud.google.com/iam/docs/workload-identity-federation-with-deployment-pipelines). The mapping and the principal (`attribute.repository/<OWNER/REPO>`) are unchanged: the condition already rejects a token from a recreated repository. A provider whose condition names the repository without that ID, or with another, is drift, refused with the fix that works: update the provider's attribute condition (`gcloud iam workload-identity-pools providers update-oidc github … --attribute-condition=…`; Task 0 ruling: Google soft-deletes a provider for 30 days and blocks its ID, so deleting is a dead end); another repository keeps the existing `already serves <other>` text and its `DRIFT_FIX` (pre-flight 14). The three fix texts that name a bare `--github` (`apply.rs:13`, `cloud.rs:166`, `auth.rs:292`) now name both options (pre-flight 3). No new host: the user pastes the ID (`gh api repos/<OWNER/REPO> --jq .id`, or `${{ github.repository_id }}` in a workflow), so `api.github.com` stays off the allowed hosts. The principal is unchanged, so another provider added to the pool `droidless` would still inherit the grant, and the docs keep saying so (pre-flight 15) — cost: one more value to type; droidless is unreleased, so no provider made by an older droidless exists outside the owner's tests. |
| D16 | **The samples' Dependabot alerts are not changed by droidless.** Alerts come from the dependency graph, not from `dependabot.yml`, which has no npm entry (so no update pull requests exist to exclude); a comment there says the omission is deliberate (M8 D18: the samples pin what they demonstrate). Dismissing alerts, or a repository auto-triage rule on the samples' manifest paths (repository-level rules filter by manifest path, https://docs.github.com/en/code-security/how-tos/secure-your-supply-chain/manage-your-dependency-security/auto-triage-dependabot-alerts), is a change on GitHub's side, so it goes to "Waiting on the owner"; `SECURITY.md` says the samples are not shipped — cost: the alerts stay open until the owner acts. |
| D17 | **`fs::rename` becomes a no-clobber rename.** `droidless_sys::rename_noreplace(from, to) -> io::Result<()>`: Linux `syscall(SYS_renameat2, AT_FDCWD, from, AT_FDCWD, to, RENAME_NOREPLACE)`, falling back to the present check-then-rename only on `EINVAL` or `ENOSYS` (a file system or kernel without it); macOS `renamex_np(from, to, RENAME_EXCL)`, falling back to check-then-rename where the volume does not support it (exFAT: ENOTSUP; Task 0 review I1); Windows `MoveFileExW(from, to, 0)` (no `MOVEFILE_REPLACE_EXISTING`, so an existing target fails). An existing target is `io::ErrorKind::AlreadyExists`, which `droidless_core::fs::rename` turns into its existing `[config] <to> exists — move it away, then try again`, through a private `fn renamed(result: io::Result<()>, to: &Path) -> Result<()>` that has a test of its own, and other Unix systems fall back to `std::fs::rename` after core's check, as the Linux fallback does (pre-flight 13). The call needs `droidless-core` to depend on `droidless-sys` (`droidless-sys = { workspace = true }`): `unsafe` cannot move into core, and a rename in each caller would leave `fs::rename` racy (pre-flight 1) — cost: the Linux fallback keeps the old window on file systems without `renameat2`. |
| D18 | **Other routed items.** Screen lock on Linux (logind) and Windows (WTS) moves to the spec's "Later": it needs a D-Bus signal watch and a Windows session notification, unrelated to distribution, and `docs/security.md` already says the lock is detected on macOS only and gives the `droidless lock` recipe. The client checking the agent's code signature waits for Developer ID signing ("Later"). M2a's M15 is closed: `finish` probes the places only after the vault asked a passphrase; `mlock`ed pages are bounded by the unlocks the agent holds and freed at its exit; a `.tmp` left by a kill is sealed (the vault's ciphertext) and the next write uses a new name — cost: a Linux or Windows user who walks away unlocked stays unlocked until the agent's timeout or `droidless lock`. |
| D19 | **The user docs.** New: `get-started`, `account`, `automate`, `ci`, `install`, `uninstall`, `troubleshooting`, `maintainers` (how the nightly releases, the first release, a failed release, the tag ruleset). Updated: `security` (verifying a release; the `test-endpoint` section answered; unsigned binaries), `systems` (the five archives and their floors), `cloud` and `credentials` (D15), `listing`, `build`, `release` (a line each linking `get-started`, and `versions.env`'s new place), `README` (index regrouped: using droidless first, then maintaining it). The root `README.md`, `CHANGELOG.md` and `CONTRIBUTING.md` stop saying "not released yet", `AGENTS.md` line 4 says "the first release waits on the maintainer", and `docs/README.md` line 3 goes with Task 9's regrouping (pre-flight 21); `docs/install.md` says the first release waits on the maintainer and, until it is out, how to build from source (`cargo install --path crates/droidless-cli --locked`) — cost: that sentence is removed after the first release (listed in program.md). |
| D20 | **What M10 does not do:** Developer ID or Windows code signing, Homebrew and other package managers, a native Windows ARM64 build, publishing to crates.io, an installer self-update. Each is in the spec's "Later" or out of scope — cost: none. |

## The roadmap's "settle first" questions

1. **Hand-written packaging scripts or `cargo-dist`:** hand-written, as in xless (D1).
2. **How the licence notices are collected:** `scripts/third-party-licenses.py` from `cargo metadata`,
   each crate's own licence files, vendored copies with recorded hashes for the rest (D7).
3. **What `install.sh` does about a `droidless` already on `PATH`:** installs its own, then names the
   other copy in a warning and how to put its own first; never removes or runs another copy (D9;
   `install.ps1` alike, D10).
4. **How the release build proves it has no `test-endpoint` feature:** the feature tree, the
   absence of `DROIDLESS_TEST_ENDPOINT` from the bytes with a positive control string, and the
   check's self-test, in every build and install leg (D6).

## Global Constraints

- The Global Constraints of M1–M9 hold, with "How every task runs": tests first and failing;
  implement; the named tests pass with clippy clean; commit. From Task 1 on, a task's red and green are also seen on CI: push the branch and run `gh workflow run ci.yml --ref m10/distribution` (`ci.yml` has `workflow_dispatch`; the run is read-only and publishes nothing), whose `scripts` job runs every script test written so far (pre-flight 9).
- **No new external crate dependency and no new crate** (one internal edge, `droidless-core` → `droidless-sys`, D17; pre-flight 1). Scripts use the Python 3 standard library only.
  Tools CI installs: git-cliff `2.14.2` (through `taiki-e/install-action`), `musl-tools`, `shellcheck` and `dash` (apt; pre-flight 18). If a task seems to need more, stop and report.
- **Pinned actions** (every `uses:` a 40-character SHA with its tag; looked up 2026-12-02 with
  `gh api repos/<repo>/git/ref/tags/<tag>`):

  | Action | SHA | Tag |
  |---|---|---|
  | `actions/checkout` | `3d3c42e5aac5ba805825da76410c181273ba90b1` | v7.0.1 |
  | `Swatinem/rust-cache` | `d1527c8f67ef9af357290475d4af4b0fab8f12e0` | v2.9.3 |
  | `taiki-e/install-action` | `fe3acb53a98b62c772db35de75ce0e4595e7ca8c` | v2.90.8 |
  | `actions/upload-artifact` | `cf430e030ddbb5b0abf93d22962f4752f3646cd9` | v7.0.2 |
  | `actions/download-artifact` | `9000827ccba6bdab643e8b6fd33ac0654aef8333` | v8.0.2 |
  | `actions/attest` | `1e69f48acb82d1966a394da916b4c1698aa569d6` | v4.2.2 |

  The local reusable workflow is referenced as `./.github/workflows/package.yml` (exempt from the rule).
- **Every workflow:** top-level `permissions: contents: read`; write permissions only on the job that
  needs them (`nightly.yml` publish: `contents: write`, `id-token: write`, `attestations: write`;
  `nightly-state.yml`: `actions: write`); `persist-credentials: false` on every checkout; a
  `timeout-minutes` on every job that runs steps (a job that calls a reusable workflow cannot take one; the called jobs carry theirs; pre-flight 18); untrusted values reach `run:` only through `env:`.
- **Outward actions:** no task pushes a tag, creates a release, dispatches `nightly.yml` with
  `publish: true`, or sets a repository setting, secret, variable or alert state. The first release
  is acceptance I5, after the owner's explicit yes.
- **No test reaches the network.** Script tests run on fixtures and `file://` releases built from
  stub binaries; the licence script's tests read a fixture `cargo metadata` document.
- **Shell:** `install.sh` is POSIX `sh` (checked with `shellcheck -s sh` and run under dash and
  busybox). Every other script is bash, `set -euo pipefail`, compatible with macOS's bash 3.2 (no
  associative arrays, `mapfile` or `${x,,}`), and works with either `sha256sum` or `shasum -a 256`.
  Python runs as `python3 -I` (or `python -I` where only that exists). A script's failure is one line
  `<script>: <cause>` on stderr and exit 1; a usage error exits 2. Every `.ps1` under `scripts/` is pure ASCII (pre-flight 7).
- **Test names** read `outcome_when_condition` in every language (Python `test_<outcome>_when_<condition>`; PowerShell `Verb_Outcome_WhenCondition`, which its runner prints as written, pre-flight 23; five names that lacked `_when_` are renamed, pre-flight 11);
  shell and PowerShell tests are functions run by the file's own runner, which prints `ok <name>` or
  `FAIL <name>: <why>` and exits non-zero on any failure.
- **Errors in Rust** keep `[stage] cause — fix` with exactly one ` — `.
- **Nothing dead at a commit**, as in M9.
- The docs clause binds at the end: Tasks 8 and 9 write the pages; the reviews of Tasks 0–7 do not ask
  for them.

## Review Focus

1. **The user's data beside the program.** With the default prefix, `~/.local/share/droidless/` holds
   the vault and a downloaded SDK; on Windows `%LOCALAPPDATA%\droidless\` holds the vault. Install,
   upgrade, a failed install and `-Uninstall` leave them byte for byte. Tasks 4, 5
   (`keeps_the_vault_and_the_sdk_when_upgrading`, `keeps_the_vault_when_the_install_fails_after_the_swap`,
   `Uninstall_KeepsTheDataDirectory_WhenTheProgramIsRemoved`, `Uninstall_KeepsOtherFiles_WhenThePrefixHoldsThem`; the rollback test fails the final rename with a stub `mv`, so it holds as root too; pre-flight 5, 6).
2. **A run that publishes when it must not.** A dispatch without `publish`, a schedule with no tag, a
   hand-pushed tag, CI not passed on the commit, a version 1.0.0. Task 7
   (`plan_publishes_nothing_when_dispatched_without_publish`, `plan_is_empty_when_no_tag_exists_on_a_schedule`).
3. **What is published differs from what was verified.** An artifact replaced between build and
   publish, a sum that does not match, a stray file in `dist/`. Task 3
   (`check_refuses_when_a_package_is_not_the_one_built`, `assets_refuse_when_dist_holds_a_sixth_archive`).
4. **Paths users really have.** A prefix with a space, a `PATH` entry with a trailing slash, a
   `HOME` with a space, a Windows user name with a non-ASCII letter. Tasks 4, 5
   (`installs_when_the_prefix_holds_a_space`, `finds_the_prefix_on_path_when_the_entry_ends_with_a_slash`,
   `Install_Works_WhenThePrefixHoldsASpaceAndANonAsciiLetter`).
5. **A partial download.** A truncated `install.sh` piped into `sh` runs nothing; a truncated archive
   fails its sum and nothing is replaced. Task 4 (`runs_nothing_when_the_script_is_truncated`,
   `replaces_nothing_when_the_archive_is_truncated`).

## File structure

| Path | Responsibility |
|---|---|
| `crates/droidless-core/{versions.env,src/versions.rs,src/versions_test.rs}`, `.github/workflows/ci.yml` (hygiene, sample), `justfile` (`package-check`, in `check`; pre-flight 20) | Task 0.1 |
| `crates/droidless-cloud/src/{lib,plan,apply,apply_test,federation,federation_test}.rs`, `crates/droidless-cli/src/{cli,commands/{auth,auth_test,cloud,cloud_test}}.rs` and tests (pre-flight 3, 15) | Task 0.2 |
| `crates/droidless-sys/src/{lib,unix,linux,macos,windows}.rs` and tests, `crates/droidless-core/src/{fs,fs_test}.rs`, `crates/droidless-core/Cargo.toml` (pre-flight 1) | Task 0.3 |
| `scripts/{stamp-version,check-release-binary,build-release}.sh`, `scripts/tests/{stamp-version,check-release-binary}.test.sh`, `scripts/tests/lib.sh`, `.github/workflows/ci.yml` (job `scripts`, Linux and macOS legs), `justfile` (`test-scripts`), `CONTRIBUTING.md` (shellcheck, dash) | Task 1 |
| `scripts/third-party-licenses.py`, `licenses/vendored/{SOURCES.tsv,*.txt}`, `scripts/tests/test_third_party_licenses.py`, `scripts/tests/fixtures/licenses/` | Task 2 |
| `scripts/{package-release,package-sums,release-assets}.sh`, `scripts/tests/{package-release,package-sums,release-assets}.test.sh`, `scripts/tests/fixtures/installers/` | Task 3 |
| `scripts/{install,verify-release}.sh`, `scripts/tests/install.test.sh` | Task 4 |
| `scripts/{install,verify-release}.ps1`, `scripts/tests/install.test.ps1`, `.github/workflows/ci.yml` (the `scripts` job's Windows legs), `CONTRIBUTING.md` (PowerShell) | Task 5 |
| `.github/workflows/{package,ci}.yml` (`ci.yml`: job `package`), `.github/dependabot.yml` | Task 6 |
| `scripts/release-plan.sh`, `scripts/tests/release-plan.test.sh`, `.github/workflows/{nightly,nightly-state}.yml`, `scripts/github-settings.sh` (comments only) | Task 7 |
| `docs/{install,uninstall,security,systems,maintainers,cloud,credentials}.md`, `docs/README.md` (the list; pre-flight 21), `README.md`, `CHANGELOG.md`, `CONTRIBUTING.md`, `SECURITY.md` | Task 8 |
| `docs/{get-started,account,automate,ci,troubleshooting,listing,build,release,README,architecture}.md`, `AGENTS.md`, `docs/acceptance-m10.md`, `docs/superpowers/program.md`, the spec | Task 9 |

---

### Task 0: Carried items

#### Part 0.1: `versions.env` inside `droidless-core` (D14)

**Files:** `git mv versions.env crates/droidless-core/versions.env`; modify
`crates/droidless-core/src/versions.rs` (L1 doc, L10), `versions_test.rs` (L55, L236),
`.github/workflows/ci.yml` (sample job: `. "$GITHUB_WORKSPACE/crates/droidless-core/versions.env"`;
the comment naming `versions.env`; hygiene gains the package step), `justfile` (`package-check`
recipe, in `check`; this task owns that line, Task 1 adds only `test-scripts`; pre-flight 20). The docs move with Task 9.

- [ ] **Step 1:** Add to `justfile`: `package-check: cargo package -p droidless-sys -p droidless-core --locked --allow-dirty` (the two together, because Task 0.3 gives core its edge to sys; pre-flight 1); run `just package-check` → FAIL (`couldn't read …/../../versions.env`).
- [ ] **Step 2:** Move the file; `const TEXT: &str = include_str!("../versions.env");`; the two test reads use `concat!(env!("CARGO_MANIFEST_DIR"), "/versions.env")`.
- [ ] **Step 3:** `just package-check` → PASS; `cargo nextest run -p droidless-core versions` → PASS; `cargo nextest run -p droidless-sdk -p droidless-cli` → PASS (they read the pins through core).
- [ ] **Step 4:** In `ci.yml` hygiene, after `cargo machete`: `- run: cargo package -p droidless-sys -p droidless-core --locked` with a comment `# droidless-core packages with droidless-sys, its only workspace dependency (M10 D17): versions.env is inside it (M10 D14).`
- [ ] **Step 5:** Commit `build(core): keep versions.env inside droidless-core so the crate packages`.

#### Part 0.2: the GitHub trust pins the repository ID (D15)

**Files:** `crates/droidless-cloud/src/{lib,plan,apply,federation}.rs`, `{apply_test,federation_test}.rs`;
`crates/droidless-cli/src/cli.rs` (`BootstrapArgs`), `commands/cloud.rs` (or wherever `Wanted` is
built), their tests (`commands/cloud_test.rs`); `crates/droidless-cli/src/commands/{auth,auth_test}.rs` (`auth service-account create` shares `BootstrapArgs`; pre-flight 3); `crates/droidless-cli/src/registry_test.rs` if it lists required arguments.

**Interfaces:**
- Produces: `pub enum Wanted { …, Github { repository: String, repository_id: u64 } }`;
  `fn condition(repository: &str, id: u64) -> String` →
  `assertion.repository == "<repository>" && assertion.repository_id == "<id>"`.
- CLI: `#[arg(long, value_name = "ID", requires = "github", value_parser = clap::value_parser!(u64).range(1..))] pub(crate) github_repository_id: Option<u64>`, and `--github` gains `requires = "github_repository_id"` (`BootstrapArgs` is also `auth service-account create`'s, so both commands take it; pre-flight 3). Help: `The repository's numeric ID (gh api repos/OWNER/REPO --jq .id), which a recreated repository does not get`.

**Rules:** Drift (`check_serves` in `federation.rs`): the expected condition is accepted; a
condition equal to the name-only form `assertion.repository == "<repo>"` is
`[account] the provider github trusts <repo> by name only — update the provider's attribute condition (see D15; Task 0 ruling)` (20);
any other text of the form `… && assertion.repository_id == "<n>"` for the same repository is
`[account] the provider github trusts <repo> with repository ID <n>, not <id> — update the provider's attribute condition (see D15; Task 0 ruling)`;
the existing "already serves <other>" stays for another repository, with `<other>` now the text
between the first pair of quotes (`federation.rs:371–374` strips one prefix and one quote, which
would print `acme/x" && assertion.repository_id == "5` for the new form) and `DRIFT_FIX`
(pre-flight 14). One ` — ` each, and each fix is the action that works. The fixes at
`apply.rs:13`, `cloud.rs:166` and `auth.rs:292` read `… --github <OWNER/REPO>
--github-repository-id <ID>`: a fix must work when followed (pre-flight 3).

| Test | Assert |
|---|---|
| `provider_body_pins_the_repository_id_when_bootstrapping_github` (cloud) | the POST body's `attributeCondition` is `assertion.repository == "acme/app" && assertion.repository_id == "123456"`; `attributeMapping` unchanged |
| `check_provider_accepts_the_provider_when_name_and_id_match` | `Ok` |
| `check_provider_is_drift_when_the_condition_names_the_repository_only` | exit 20, cause `the provider github trusts acme/app by name only` |
| `check_provider_is_drift_naming_the_id_when_it_pins_another` | cause `… trusts acme/app with repository ID 999, not 123456`, with the delete-the-provider fix (pre-flight 14) |
| `check_provider_is_drift_naming_the_other_repository_when_it_serves_another` | cause `already serves acme/x`, with no quote residue, and `DRIFT_FIX` (pre-flight 14) |
| `bootstrap_is_exit_64_when_github_is_given_without_its_repository_id` (cli) | no request sent |
| `bootstrap_is_exit_64_when_the_repository_id_is_zero` | |
| `bootstrap_is_exit_64_when_the_repository_id_is_given_without_github` | |

Existing tests follow the new option and texts: `auth_test.rs:460–480`'s `create --github acme/app`
passes `--github-repository-id 123456` and asserts the new fix text; `apply_test.rs:263,294` and
`cloud_test.rs:500` assert the fixes above (pre-flight 3).

- [ ] **Steps 1–5** (`cargo nextest run -p droidless-cloud -p droidless-cli federation bootstrap`; existing bootstrap tests gain `--github-repository-id 123456`; the `apply` and `auth service-account create` tests follow the new fix texts); commit `feat(cloud): pin the github trust to the repository's numeric id`.

#### Part 0.3: a no-clobber rename (D17)

**Files:** `crates/droidless-sys/src/{lib,linux,macos,windows,unix}.rs` and their tests;
`crates/droidless-core/src/fs.rs` (`rename`, L322), `fs_test.rs`; `crates/droidless-core/Cargo.toml` (`droidless-sys = { workspace = true }`; pre-flight 1).

**Interfaces:** `pub fn rename_noreplace(from: &Path, to: &Path) -> std::io::Result<()>` in
`droidless-sys`, one implementation per system (each `unsafe` block under `// SAFETY:`); an existing
target is `ErrorKind::AlreadyExists`. `droidless_core::fs::rename` keeps its signature: it keeps the
`exists(to)` pre-check (for the clear error on every system and the Linux fallback), then calls
`rename_noreplace`, mapping `AlreadyExists` to the same `[config] <to> exists — move it away, then try again`. The mapping is a private `fn renamed(result: io::Result<()>, to: &Path) -> Result<()>`, which has its own test. Other Unix systems (neither Linux nor macOS, `lib.rs:11`) fall back to `std::fs::rename` after core's check, as the Linux fallback does (pre-flight 13). With this call `droidless-core` depends on `droidless-sys`, which `docs/architecture.md` records in Task 9 (pre-flight 1).

| Test | Assert |
|---|---|
| `rename_noreplace_moves_the_file_when_the_target_is_absent` (sys) | source gone, target holds the bytes |
| `rename_noreplace_is_already_exists_when_the_target_is_a_file` | both files unchanged |
| `rename_noreplace_is_already_exists_when_the_target_is_a_directory` | |
| `rename_noreplace_is_already_exists_when_the_target_is_a_dangling_symlink` (`#[cfg(unix)]`) | the link unchanged |
| `rename_noreplace_is_already_exists_when_the_target_is_a_junction` (`#[cfg(windows)]`; the junction made with `cmd /c mklink /J`, allowed in droidless-sys) | junction and its target unchanged |
| `rename_refuses_when_the_target_is_a_junction` (core, `#[cfg(windows)]`; the junction made through the real `ProcessRunner`, since `process::Command` is allowed only in `process.rs` and `droidless-sys`; pre-flight 13) | exit 10, cause names the target |
| `rename_reports_the_target_exists_when_the_system_says_already_exists` (core, on `renamed`) | `Err(AlreadyExists)` becomes `[config] <to> exists — move it away, then try again`, exit 10; `rename_moves_a_directory_when_the_target_is_absent` is dropped, because `fs_test.rs:896` already has `…_is_free` (pre-flight 13) |

- [ ] **Steps 1–5** (`just package-check` stays green with the new core → sys edge; Windows tests run on GitHub's runner; locally `cargo clippy --target x86_64-pc-windows-msvc --tests -p droidless-sys -p droidless-core`); commit `fix(fs): rename without replacing a target that appears meanwhile`.

---

### Task 1: The release binary

**Files:** Create `scripts/stamp-version.sh`, `scripts/check-release-binary.sh`,
`scripts/build-release.sh`, `scripts/tests/lib.sh` (the runner: `run_tests <name>…`, `ok`,
`fail`, `tmpdir`), `scripts/tests/stamp-version.test.sh`, `scripts/tests/check-release-binary.test.sh`,
`scripts/tests/fixtures/stamp/` (a two-crate workspace: `Cargo.toml` with `[workspace.package] version = "0.0.0"`, `[workspace.dependencies] fixture-core = { version = "0.0.0", path = "crates/fixture-core" }`, `Cargo.lock`, two crates with empty `src/lib.rs`, no external dependency). Modify `.github/workflows/ci.yml` (job `scripts`, Linux and macOS legs; aggregator `needs` gains `scripts`), `justfile` (`test-scripts`: the shell tests, the Python tests and `shellcheck` when it is installed; added to `check`), `CONTRIBUTING.md` (shellcheck and dash) — moved here from Task 6 so the first script test runs on CI the day it lands (pre-flight 9).

**Interfaces:**
- `scripts/stamp-version.sh [--root <dir>] <version>`: `<version>` matches
  `^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.]+)?$` (else exit 2). Refuses unless `[workspace.package]`
  `version` is `0.0.0` (`stamp-version: Cargo.toml is at <v>, not 0.0.0 — stamp a clean checkout`).
  Rewrites that line and every `version = "0.0.0", path = "crates/` in `[workspace.dependencies]`,
  runs `cargo update --workspace --offline` (it needs the registry fetched; `build-release.sh` fetches first; pre-flight 2), then checks `cargo metadata --no-deps --offline
  --format-version 1` lists every workspace member at `<version>`; prints `stamped <version>`.
  `--root` defaults to the script's parent directory (tests pass the fixture's copy).
- `scripts/check-release-binary.sh strings <binary>` and
  `scripts/check-release-binary.sh <linux|macos|windows> <x86_64|arm64> <binary>` (the second runs
  `strings` first). Failures, one line each:
  `check-release-binary: <binary> holds DROIDLESS_TEST_ENDPOINT: it was built with the test-endpoint feature`;
  `check-release-binary: <binary> does not hold DROIDLESS_NO_SECRET_STORE, so the search proves nothing`;
  linux: `… is not static: it asks for an interpreter` (a `PT_INTERP` in `readelf -lW`), `… needs <lib>`
  (a `NEEDED` in `readelf -dW`), `… is not <arch>` (`readelf -hW` machine `Advanced Micro Devices X86-64` / `AArch64`);
  macos: `codesign --verify --strict` fails, `lipo -archs` is not `x86_64`/`arm64`;
  windows: `… imports VCRUNTIME140.dll or a UCRT library: build with +crt-static` (a case-insensitive
  byte search for `vcruntime140.dll` and `api-ms-win-crt-`). The searches use `LC_ALL=C grep -a -c -F`
  (`-i` for the Windows names).
- `scripts/build-release.sh <version> <target> <out-dir>`: target → name
  (`x86_64-unknown-linux-musl` linux-x86_64, `aarch64-unknown-linux-musl` linux-arm64,
  `x86_64-apple-darwin` macos-x86_64, `aarch64-apple-darwin` macos-arm64, `x86_64-pc-windows-msvc`
  windows-x86_64; anything else exit 2). In order: `cargo fetch --locked` (no `--target`, so every platform's crates are fetched; pre-flight 2); `stamp-version.sh <version>` unless Cargo.toml
  already says it; `rustup target add <target>`; D6(a)'s feature-tree refusal (`-e normal,build,features`; pre-flight 17)
  (`build-release: droidless-cli would build droidless-http with test-endpoint`); the build with D4's
  environment; on macOS D5's `codesign`; `check-release-binary.sh <os> <arch> <binary>`;
  `third-party-licenses.py --target <target> <work>/licenses` (Task 2; `<work>` is `target/release-work/<target>/`, and `<out-dir>` holds only the archive, so the upload glob `dist/droidless-*` catches nothing else; pre-flight 18); `package-release.sh`
  (Task 3); prints the archive's path. Tasks 2 and 3 fill in the last two calls; until then the
  script stops after the check with `build-release: packaging is not written yet` (exit 1), and
  `#` comments name Tasks 2 and 3.

**Rules (`ci.yml`'s `scripts` job, moved here from Task 6; pre-flight 9):** 15 min, matrix
`ubuntu-24.04` and `macos-15` (Task 5 adds `windows-2025`). Linux runs `sudo apt-get update`,
`sudo apt-get install -y shellcheck dash`, `shellcheck scripts/*.sh scripts/tests/*.sh` (shellcheck
reads `install.sh`'s `#!/bin/sh` and checks it as `sh`), every `scripts/tests/*.test.sh`, the Python
tests once `scripts/tests/test_*.py` exist, and the ASCII check
`git ls-files 'scripts/*.ps1' | xargs -r env LC_ALL=C grep -nP '[^\x00-\x7F]'`, which must print nothing
(pre-flight 7); macOS runs every `*.test.sh` (macOS bash 3.2 and `/bin/sh`). `just test-scripts`
runs `for t in scripts/tests/*.test.sh; do bash "$t"; done`, the Python tests, and `shellcheck` when
it is installed; `check` gains it (`package-check` is Task 0.1's, pre-flight 20).

| Test | Assert |
|---|---|
| `stamp_rewrites_the_workspace_and_its_dependencies_when_given_a_version` | fixture `Cargo.toml` says `0.4.1` in both places; `cargo metadata` lists both crates at 0.4.1; `Cargo.lock` updated |
| `stamp_accepts_a_pre_release_when_ci_packages` | `0.0.0-dev` |
| `stamp_is_exit_2_when_the_version_is_not_semver` | `1.2`, `v1.2.3`, empty; nothing changed |
| `stamp_refuses_when_the_checkout_is_already_stamped` | second run exit 1, message as above |
| `check_passes_when_the_bytes_hold_the_control_and_not_the_endpoint` | fixture file `…DROIDLESS_NO_SECRET_STORE…` |
| `check_fails_when_the_bytes_hold_the_test_endpoint` | both strings present: exit 1 naming `DROIDLESS_TEST_ENDPOINT` |
| `check_fails_when_the_bytes_hold_neither_string` | exit 1, "proves nothing" |
| `check_fails_on_linux_when_the_binary_is_dynamic` (Linux only) | a copy of `/bin/ls` with the control string appended: exit 1, "asks for an interpreter" |
| `check_fails_on_windows_when_the_bytes_name_vcruntime` | fixture with control + `VCRUNTIME140.dll`: exit 1 |
| `check_is_exit_2_when_the_system_is_unknown` | |

- [ ] **Step 1:** Write the tests and fixture. **Step 2:** `bash scripts/tests/stamp-version.test.sh; bash scripts/tests/check-release-binary.test.sh` → FAIL (no scripts).
- [ ] **Step 3:** Write the three scripts, `just test-scripts`, the `scripts` job and the `CONTRIBUTING.md` lines.
- [ ] **Step 4:** Tests → PASS; `shellcheck scripts/{stamp-version,check-release-binary,build-release}.sh scripts/tests/*.sh` → clean. On the Mac: `scripts/build-release.sh 0.0.0-dev aarch64-apple-darwin target/dist` stops at "packaging is not written yet" after the check passed; `git checkout Cargo.toml Cargo.lock` afterwards. Then push the branch and run `gh workflow run ci.yml --ref m10/distribution`: the `scripts` job's Linux and macOS legs → PASS; record it (pre-flight 9).
- [ ] **Step 5:** Commit `build: stamp, build and check the release binary without the test endpoint`.

### Task 2: Third-party licence notices (D7)

**Files:** Create `scripts/third-party-licenses.py`, `licenses/vendored/SOURCES.tsv`,
`licenses/vendored/{rust-LICENSE-MIT.txt,rust-LICENSE-APACHE.txt,rust-COPYRIGHT.txt,musl-COPYRIGHT.txt}`
(fetched byte for byte from `https://raw.githubusercontent.com/rust-lang/rust/1.100.1/{LICENSE-MIT,LICENSE-APACHE,COPYRIGHT}` and `https://git.musl-libc.org/cgit/musl/plain/COPYRIGHT?h=v1.2.5`, each sha256 recorded), and a vendored file for every crate the first real run names as shipping none;
`scripts/tests/test_third_party_licenses.py`, `scripts/tests/fixtures/licenses/` (a metadata JSON
whose `manifest_path`s point at fixture package directories that hold licence files and no `Cargo.toml`, so lanekeep's `approved-dependencies` has nothing to scan; pre-flight 16). Modify `scripts/build-release.sh` (the
call), `typos.toml` (exclude `licenses/vendored/`).

**Interfaces:** `python3 -I scripts/third-party-licenses.py --target <triple> [--metadata <file>] <out-dir>`
(`--metadata` replaces running `cargo metadata`, for tests). Writes
`<out-dir>/<crate>-<version>/<file>` per crate, `<out-dir>/rust/`, `<out-dir>/droidless-artifact-proto/{NOTICE,SOURCES.txt,LICENSE-APACHE}`,
`<out-dir>/gradle-wrapper/{SOURCES.txt,LICENSE-APACHE}` (the Apache text from the root `LICENSE-APACHE`),
`<out-dir>/musl/COPYRIGHT` for `*-linux-musl`, and `<out-dir>/README.md`: one line of intro, then a
table `| Component | Version | Licence | Files |` sorted by name. Fails (exit 1):
`third-party-licenses: <name> <version> ships no licence file — copy its licence into licenses/vendored/ and add its line to SOURCES.tsv`;
`third-party-licenses: licenses/vendored/<file> does not match SOURCES.tsv (got <a>, want <b>)`;
`third-party-licenses: no package droidless-cli in the metadata`.

| Test | Assert |
|---|---|
| `test_writes_each_crates_licence_files_when_the_metadata_lists_them` | `LICENSE-MIT` and `LICENSE-APACHE` of fixture `alpha 1.0.0` copied byte for byte |
| `test_follows_only_normal_dependencies_when_walking_from_droidless_cli` | the build dependency `cc` and the dev dependency `assert_cmd` are absent |
| `test_skips_workspace_members_when_walking` | no `droidless-core-0.0.0/` |
| `test_uses_the_vendored_file_when_a_crate_ships_none` | |
| `test_fails_naming_the_crate_when_it_ships_no_licence_and_none_is_vendored` | message as above |
| `test_fails_when_a_vendored_file_does_not_match_its_sha256` | |
| `test_adds_the_proto_notice_and_the_gradle_shell_when_any_target_is_given` | both directories present (renamed; pre-flight 23) |
| `test_adds_musl_only_when_the_target_is_linux_musl` | absent for `x86_64-pc-windows-msvc` |
| `test_index_lists_every_component_when_a_crate_is_vendored` | `README.md` rows for each crate, Rust, musl, the protos, the Gradle shell (renamed; pre-flight 23) |

- [ ] **Step 1:** Write the tests and fixtures. **Step 2:** `python3 -I -m unittest discover -s scripts/tests -p 'test_*.py'` → FAIL.
- [ ] **Step 3:** Write the script; fetch the four vendored files and record their sha256; `SOURCES.tsv` expects one crate row today, `linux-keyutils 0.2.5`, the only crate that ships no licence file (both musl targets; pre-flight 16).
- [ ] **Step 4:** Tests → PASS. Real run: `python3 -I scripts/third-party-licenses.py --target x86_64-unknown-linux-musl target/notices` and the same for `aarch64-apple-darwin` and `x86_64-pc-windows-msvc`; vendor each crate it names (its licence from the crate's repository at the version's tag, URL and sha256 in `SOURCES.tsv`) until all three pass; check `target/notices/README.md` lists `flate2`, `ring`, `webpki-roots` (CDLA-Permissive-2.0; the tree ships `webpki-roots`, not `webpki-root-certs`; pre-flight 16).
- [ ] **Step 5:** Commit `build: collect the third-party licence notices for each release target`.

### Task 3: Archives, sums and the release's assets (D8)

**Files:** Create `scripts/package-release.sh`, `scripts/package-sums.sh`, `scripts/release-assets.sh`,
their tests in `scripts/tests/`, and `scripts/tests/fixtures/installers/` (two stub installers, `install.sh` and `install.ps1`; pre-flight 4). Modify `scripts/build-release.sh` (the packaging call; the
"not written yet" stop goes).

**Interfaces:**
- `scripts/package-release.sh <os> <arch> <version> <binary> <licences-dir> <out-dir>`: writes D8's
  archive into `<out-dir>`, runs its own `--check` on it, prints its path. `os-arch` must be one of
  the five (else exit 2). `scripts/package-release.sh --check <os> <arch> <version> <archive>`: the
  entries are D8's fixed ones plus a `licenses/README.md`, and anything else only under `share/droidless/licenses/`, which varies per target (any extra or missing one is named; pre-flight 26), the binary is mode 755 (tar), every
  tar entry is owned by 0:0, `share/droidless/VERSION` is `<version>\n`; the zip is listed with
  `python3 -I -m zipfile -l`; the tar's owners and modes are read with `python3 -I`'s `tarfile` on every system, since GNU tar and bsdtar print them differently (pre-flight 26).
- `scripts/package-sums.sh one <name> <dir>` → `<name>=<sha256>`; `all <version> <name>=<sha256>…`
  → five lines `<sha256>  <file>` sorted by file (refuses a missing, repeated or malformed one);
  `check <sums-file> <dir>` refuses a package in `<dir>` not in the list, one listed but absent, and
  one whose sum differs (`<file> is not the one that was built (<got>, not <want>)`). As xless's.
- `scripts/release-assets.sh <version> <dist> [<installers-dir>]`: `<dist>` must hold exactly the five archives
  (`--check` each), then writes `<dist>/SHA256SUMS` (seven lines: the archives and the two installers,
  sorted) and copies `install.sh` and `install.ps1` from `<installers-dir>` (default: the script's own directory, `scripts/`) into `<dist>`. The workflows call it without the argument; each task's commit is testable on its own (pre-flight 4).

| Test | Assert |
|---|---|
| `package_writes_the_layout_when_given_a_linux_binary` | `tarfile` lists D8's entries, top dir `droidless-1.2.3-linux-x86_64/`, 0/0, `bin/droidless` 755 |
| `package_writes_a_zip_with_droidless_exe_when_the_os_is_windows` | |
| `package_is_exit_2_when_the_pair_is_windows_arm64` | |
| `check_refuses_an_extra_file_when_the_archive_holds_one` | names it (renamed; pre-flight 11) |
| `check_accepts_any_file_when_it_is_under_the_licences_directory` | a per-target licences subtree passes (pre-flight 26) |
| `check_refuses_the_archive_when_its_version_file_differs` | (renamed; pre-flight 11) |
| `sums_all_is_sorted_when_given_five_packages` | |
| `check_refuses_when_a_package_is_not_the_one_built` | one byte changed after `one` |
| `assets_write_seven_sums_and_both_installers_when_dist_is_complete` | `sha256sum -c SHA256SUMS` passes in `<dist>` (installers from the fixture directory; pre-flight 4) |
| `assets_refuse_when_dist_holds_a_sixth_archive` | |
| `assets_refuse_when_an_archive_is_missing` | |

- [ ] **Steps 1–4** as in Task 1 (stub binaries are two-line shell scripts; the licences dir and the installers dir fixtures); on the Mac, `scripts/build-release.sh 0.0.0-dev aarch64-apple-darwin target/dist` now prints `target/dist/droidless-0.0.0-dev-macos-arm64.tar.gz` and `--check` passes; restore `Cargo.toml` and `Cargo.lock`.
- [ ] **Step 5:** Commit `build: package release archives and their checksums`.

### Task 4: `install.sh` (D9)

**Files:** Create `scripts/install.sh`, `scripts/verify-release.sh`, `scripts/tests/install.test.sh`.

**Interfaces:**
- `install.sh [--prefix <dir>]`; environment `DROIDLESS_PREFIX`, `DROIDLESS_VERSION`,
  `DROIDLESS_RELEASE_BASE`, and for tests `DROIDLESS_UNAME_S`, `DROIDLESS_UNAME_M`. Outputs:
  `downloading <archive>`; `droidless <version> installed to <prefix>/bin/droidless`; when not on
  `PATH`, xless's three lines with `export PATH="<prefix>/bin:$PATH"`; the D9 warning
  `install.sh: warning: <other> comes first on your PATH, so "droidless" runs it, not <prefix>/bin/droidless — remove it, or put <prefix>/bin before its directory on PATH`
  (stderr); last line `next: droidless --help, or https://github.com/fmsouza/droidless/blob/main/docs/get-started.md`.
  Refusals (`install.sh: <cause>`, exit 1): an `http://` or other base; an unknown system or
  architecture; a sum mismatch (`sha256 mismatch for <archive> (got <a>, want <b>); nothing was installed`);
  `SHA256SUMS does not list <archive>`; no curl or GNU wget for an `https://` base (busybox wget is refused; pre-flight 25); no `sha256sum` or
  `shasum`; root on macOS with another user's `HOME`.
- `scripts/verify-release.sh <version> <dist>`: lays out `<tmp>/rel/download/v<version>/` and
  `<tmp>/rel/latest/download/` from `<dist>`, installs twice with `<dist>/install.sh` into fresh
  prefixes (pinned with `DROIDLESS_VERSION`, then latest), and checks each: `droidless --version` is
  `droidless <version>`, `share/droidless/VERSION`, `check-release-binary.sh strings`, and on macOS
  `codesign --verify --strict`.

The test builds a `file://` release with `package-release.sh` from stub binaries (`#!/bin/sh` printing
`droidless <version> <os> <arch>`) for both systems and both architectures, runs `install.sh` under
`dash` when present (else `sh`), with a `PATH` of symlinks to the needed tools only, and `HOME` in a
temporary directory.

| Test | Assert |
|---|---|
| `installs_the_latest_when_no_version_is_given` | binary prints `droidless 1.2.3 linux x86_64`; `VERSION`; no `.droidless-install.*` left |
| `installs_the_pinned_version_when_droidless_version_has_a_v` | `v1.3.0` |
| `installs_with_cp_when_curl_and_wget_are_absent_and_the_base_is_file` | |
| `refuses_the_release_base_when_it_is_http` | nothing written (renamed; pre-flight 11) |
| `installs_the_latest_when_it_is_a_pre_release` | a release whose only version is `0.0.0-dev`, as CI's, is what "latest" resolves to (pre-flight 25) |
| `replaces_nothing_when_the_archive_is_truncated` | the old binary and `VERSION` unchanged; exit 1 with the mismatch line |
| `refuses_when_sha256sums_does_not_list_the_archive` | |
| `keeps_the_vault_and_the_sdk_when_upgrading` | `share/droidless/vault/x` (0600, in a 0700 dir) and `share/droidless/sdk/y` byte and mode for mode |
| `keeps_the_vault_when_the_install_fails_after_the_swap` | a stub `mv`, first on the tool `PATH`, fails only when its last argument is `<prefix>/bin/droidless` and passes every other call to the real `mv`, so the failure is at the final rename, as root or not: old `VERSION` and `licenses/` back, vault intact, no `.droidless-install.*` or `.droidless.new.*` left, exit 1 (pre-flight 5) |
| `warns_naming_the_other_when_another_droidless_is_earlier_on_path` | stderr names `<other>/droidless`; exit 0; the other file unchanged and never run (it writes a marker if run) |
| `prints_no_path_hint_when_the_prefix_is_on_path` | |
| `finds_the_prefix_on_path_when_the_entry_ends_with_a_slash` | |
| `prints_the_export_line_when_the_prefix_is_not_on_path` | names `.zshrc` for `SHELL=/bin/zsh` |
| `installs_when_the_prefix_holds_a_space` | |
| `picks_arm64_when_rosetta_reports_x86_64_on_a_mac` | stub `sysctl` answers 1 |
| `refuses_on_a_mac_when_root_runs_it_with_another_users_home` | stub `id -u` answers 0 |
| `refuses_the_architecture_when_uname_reports_riscv64` | `DROIDLESS_UNAME_M=riscv64` (renamed; pre-flight 11) |
| `runs_nothing_when_the_script_is_truncated` | the first half of `install.sh` piped into `sh`: no file written |

- [ ] **Steps 1–4** as in Task 1 (`bash scripts/tests/install.test.sh`; `shellcheck -s sh scripts/install.sh`; on the Mac, `scripts/verify-release.sh 0.0.0-dev <dist>` → PASS over a dist holding Task 3's real archive for the Mac's architecture and stub archives for the other four, assembled with `release-assets.sh`, given an installers directory that holds the real `install.sh` and a one-line placeholder `install.ps1`, which Task 5 has not written; pre-flight 4). Push and run `gh workflow run ci.yml --ref m10/distribution` → the `scripts` job's Linux and macOS legs PASS (pre-flight 9).
- [ ] **Step 5:** Commit `feat: install droidless on linux and macos with install.sh`.

### Task 5: `install.ps1` (D10)

**Files:** Create `scripts/install.ps1`, `scripts/verify-release.ps1`, `scripts/tests/install.test.ps1`. Modify `.github/workflows/ci.yml` (the `scripts` job's Windows legs; pre-flight 9), `CONTRIBUTING.md` (PowerShell for the Windows tests).

**Interfaces:**
- `install.ps1 [-Version <x.y.z>] [-Prefix <dir>] [-Uninstall]`; environment `DROIDLESS_VERSION`,
  `DROIDLESS_PREFIX`, `DROIDLESS_UNINSTALL=1`, `DROIDLESS_ALLOW_ELEVATED=1`, `DROIDLESS_RELEASE_BASE`.
  Messages mirror `install.sh`'s (`droidless <v> installed to <prefix>\bin\droidless.exe`; the warning
  for an earlier `droidless.exe`; `install.ps1: <cause>` thrown on a refusal); the file is pure ASCII (5.1 reads a BOM-less file as ANSI), so the ` — ` of the mirrored warning, and any other non-ASCII character in a message or a path, is built at run time (`[char]0x2014`, `[char]0x00E4`; pre-flight 7). `-Uninstall` removes only what `install.ps1` owns: `<prefix>\bin\droidless.exe`, `<prefix>\share\droidless\VERSION` and `<prefix>\share\droidless\licenses\`, then each of `share\droidless`, `share`, `bin` and `<prefix>` only if left empty, and the `Path` entry; it refuses a prefix that is, or lies inside, `%LOCALAPPDATA%\droidless` or `%APPDATA%\droidless` (`install.ps1: <prefix> is droidless's data directory — choose another prefix`; pre-flight 6). Elevated refusal:
  `install.ps1: this terminal is elevated ("as administrator"), and what it installs may be another user's: use one that is not, or set DROIDLESS_ALLOW_ELEVATED=1 where there is no other (a CI runner)`.
- `scripts/verify-release.ps1 <version> <dist>`: as `verify-release.sh`, installing into fresh
  prefixes under `$env:RUNNER_TEMP` (or `$env:TEMP`), checking `droidless.exe --version`,
  `share\droidless\VERSION`, and D6(b) in PowerShell (`[IO.File]::ReadAllBytes`, ASCII search for
  both strings). It runs `-Uninstall` for each prefix it installed, in a `finally`, so a release check leaves the machine as it found it (pre-flight 27).

The test builds zips and `SHA256SUMS` itself with `System.IO.Compression.ZipFile` (stub
`droidless.exe` files holding a marker text; nothing is run), installs into `-Prefix` directories
under a temporary folder, and runs the registry cases only when `DROIDLESS_TEST_REAL_PATH=1` (the `scripts` job's Windows legs set it), saving and restoring `HKCU\Environment\Path` around each; otherwise they print `skip <name>: set DROIDLESS_TEST_REAL_PATH=1 to change this user's Path`, as the system-store tests are opt-in, so a developer's real `Path` is never changed by accident (pre-flight 8).

| Test | Assert |
|---|---|
| `Install_PutsTheProgramAndAddsThePathOnce_WhenRunTwice` | one `Path` entry; `REG_EXPAND_SZ` kept |
| `Install_RefusesAndChangesNothing_WhenTheSumDoesNotMatch` | |
| `Install_Refuses_WhenElevatedWithoutAllowElevated` | (skipped with a printed reason when the runner is not elevated) |
| `Install_Warns_WhenAnotherDroidlessComesFirstOnPath` | names it; exit normal |
| `Install_Works_WhenThePrefixHoldsASpaceAndANonAsciiLetter` | `C:\…\Prog ram ä\droidless`, the letter built with `[char]0x00E4` (pre-flight 7) |
| `Uninstall_KeepsTheDataDirectory_WhenTheProgramIsRemoved` | a fake `%LOCALAPPDATA%\droidless\vault\x` (redirected `LOCALAPPDATA`) untouched; `Path` entry gone |
| `Uninstall_KeepsOtherFiles_WhenThePrefixHoldsThem` | a custom `-Prefix` that holds `notes.txt` and `bin\other.exe`: both survive; the three owned paths and the `Path` entry are gone; `share` and the prefix stay, being non-empty (pre-flight 6) |
| `Install_Refuses_WhenThePrefixIsTheDataDirectory` | `-Prefix` equal to, or inside, the fake `%LOCALAPPDATA%\droidless`: refused, nothing written (pre-flight 6) |
| `Install_RefusesAnHttpBase_WhenOneIsGiven` | |

PowerShell names follow `Verb_Outcome_WhenCondition` because the runner prints them as written; the
reviewer reads them as `outcome_when_condition` (an exception the Global Constraints now list; pre-flight 23).

- [ ] **Step 1:** Write the tests; add the Windows legs to `ci.yml`'s `scripts` job (`windows-2025`, `scripts/tests/install.test.ps1` with `shell: powershell` and again with `shell: pwsh`, `DROIDLESS_TEST_REAL_PATH: '1'`) and the PowerShell line to `CONTRIBUTING.md`. The Linux leg's ASCII check (Task 1) covers the new `.ps1` files. **Step 2:** push, `gh workflow run ci.yml --ref m10/distribution` → the Windows `scripts` legs FAIL (no `install.ps1`); record it.
- [ ] **Step 3:** Write `install.ps1` and `verify-release.ps1`. **Step 4:** push, run it again → the Windows `scripts` legs PASS on `powershell` and `pwsh`; record the result (pre-flight 9). Locally, if `pwsh` is installed, `pwsh -NoProfile -File scripts/tests/install.test.ps1` runs the platform-independent cases and skips the registry ones.
- [ ] **Step 5:** Commit `feat: install droidless on windows with install.ps1`.

### Task 6: Package and install in CI (D12)

**Files:** Create `.github/workflows/package.yml`. Modify `.github/workflows/ci.yml` (jobs
`package`; the aggregator's `needs` gains `package`, after Task 1's `scripts`: `[lint, test, system-store, lanekeep, hygiene, real-jdk, image, scripts, package]`),
`.github/dependabot.yml` (D16's comment). The `scripts` job, `just test-scripts` and `CONTRIBUTING.md` moved to Tasks 1 and 5 (pre-flight 9).

**Rules (`package.yml`):**
- `on: workflow_call` with inputs `version` (string, required), `ref` (string, default `''`);
  output `sums` from job `sums`. `permissions: contents: read`.
- Job `build`, `name: build (${{ matrix.name }})`, `timeout-minutes: 60`, `fail-fast: false`, matrix
  `include` of five `{name, runner, target}` (D4). Steps: checkout (`ref: ${{ inputs.ref }}`,
  `persist-credentials: false`); `rustup toolchain install`; rust-cache (`key: release-${{ matrix.target }}`,
  `save-if` main); on Linux `sudo apt-get update && sudo apt-get install -y musl-tools`;
  `shell: bash` `scripts/build-release.sh "$VERSION" "$TARGET" dist` (values through `env:`);
  `scripts/package-sums.sh one "$NAME" dist >> "$GITHUB_OUTPUT"` (step id `sum`); upload-artifact
  `name: package-${{ matrix.name }}`, `path: dist/droidless-*`, `if-no-files-found: error`,
  `retention-days: 3`. Job outputs: one per name (`linux-x86_64: ${{ steps.sum.outputs.linux-x86_64 }}`, …).
- Job `sums` (`ubuntu-24.04`, 5 min): `package-sums.sh all` from the five outputs → output `sums`
  (multi-line through the `<<END` form).
- Job `install`, `name: install (${{ matrix.name }})`, 20 min, matrix of D12's six legs `{name, runner, shell}` (pre-flight 18).
  Steps: checkout (`ref: ${{ inputs.ref }}`, `persist-credentials: false`; pre-flight 18); download-artifact `pattern: package-*`, `merge-multiple: true`, `path: dist`;
  `package-sums.sh check` against `needs.sums.outputs.sums` (`shell: bash`, as every bash step on the Windows legs; pre-flight 18); `release-assets.sh "$VERSION" dist`;
  then on Linux and macOS `scripts/verify-release.sh "$VERSION" dist`; on Linux also
  `docker run --rm -v "$PWD:/w:ro" alpine:3.24@sha256:f59abe656b692d901e184be3445e084786602108599d2a51d229c0f5a48c71bf sh -c '<lay out /tmp/rel from /w/dist>; DROIDLESS_RELEASE_BASE=file:///tmp/rel sh /w/dist/install.sh && test "$(/root/.local/bin/droidless --version)" = "droidless $VERSION" && test "$(grep -c DROIDLESS_TEST_ENDPOINT /root/.local/bin/droidless)" = 0'`
  (the version passed with `-e VERSION`; the `grep -c` is D6(b) on the installed binary, pre-flight 17); on Windows `scripts/verify-release.ps1 $env:VERSION dist`
  with `shell: powershell` and again with `shell: pwsh`, `DROIDLESS_ALLOW_ELEVATED: '1'`.
- `ci.yml` job `package`: `uses: ./.github/workflows/package.yml`, `with: { version: 0.0.0-dev }`; the calling job takes no `timeout-minutes`, the called jobs carry theirs (pre-flight 18).
- The `ci.yml` job `scripts` and `just test-scripts` are Task 1's (Linux and macOS legs) and Task 5's
  (Windows legs); this task adds only `package` (pre-flight 9, 20).

- [ ] **Step 1:** `lanekeep check --format agent` → clean on the new workflow (pins, local `./` exempt).
- [ ] **Step 2:** `just test-scripts` → PASS locally (Task 1's recipe, unchanged here).
- [ ] **Step 3:** Push the branch; the pull request's `package` job → green on every leg (`scripts` has been green since Task 1); `gh workflow run ci.yml --ref m10/distribution` runs it before the pull request exists. Record each leg's duration in the ledger. Fix on the branch until green.
- [ ] **Step 4:** Commit `ci: build, package and install every release archive on each pull request`.

### Task 7: The nightly (D2, D3, D11, D13)

**Files:** Create `scripts/release-plan.sh`, `scripts/tests/release-plan.test.sh`,
`.github/workflows/nightly.yml`, `.github/workflows/nightly-state.yml`. Modify
`scripts/github-settings.sh` (comments only: "the future nightly.yml" becomes "nightly.yml", and
the tag-ruleset comment names `scripts/release-plan.sh`; no setting changes).

**Interfaces:** `scripts/release-plan.sh` reads `EVENT` (`schedule` | `workflow_dispatch`),
`FIRST_VERSION`, `PUBLISH` (`true` | `false` | empty), `GH_REPO`; runs `git`, `git-cliff` and `gh`
from `PATH` (tests stub the last two); prints to stdout exactly three lines `version=<v or empty>`,
`sha=<40 hex>`, `publish=<true|false>` (no `prev`: nothing reads it; pre-flight 19) (the workflow appends them to
`$GITHUB_OUTPUT`); explanations go to stderr as `::notice::`/`::warning::`/`::error::` lines.
Decision order: D2 and D3 as written; with no `v*` tag and no `first_version`, on either event, it prints `version=`, `publish=false` and `::notice::no v* tag: the first release is dispatched with first_version` (pre-flight 19); refusals exit 1:
`release-plan: the tag <t> has no GitHub release: it was not made by nightly.yml — disable the "release tags" ruleset, delete the tag, enable the ruleset`;
`release-plan: first_version is for the first release only; <t> exists`;
`release-plan: first_version <v> is not 0.x.y`;
`release-plan: git-cliff proposes <v>; droidless stays 0.x until every milestone is accepted`;
on a dispatch only, `release-plan: ci.yml has not passed on <sha>` (a schedule prints a warning and an empty version).

**Rules (`nightly.yml`):** `on: schedule: cron '0 3 * * *'` and `workflow_dispatch` with inputs
`first_version` (string, default `''`) and `publish` (boolean, default `false`); `permissions:
contents: read`; `concurrency: {group: nightly, cancel-in-progress: false}`.
- `plan` (`if: github.ref == 'refs/heads/main'`, 10 min, `contents: read`, `actions: read`): checkout
  with `fetch-depth: 0`, `fetch-tags: true`; install-action `git-cliff@2.14.2`;
  `scripts/release-plan.sh >> "$GITHUB_OUTPUT"` with `EVENT`, `FIRST_VERSION: ${{ inputs.first_version }}`,
  `PUBLISH: ${{ inputs.publish }}`, `GH_TOKEN`, `GH_REPO` in `env:`.
- `package` (`if: needs.plan.outputs.version != ''`): `uses: ./.github/workflows/package.yml` with
  `version` and `ref: ${{ needs.plan.outputs.sha }}`.
- `publish` (`if: needs.plan.outputs.publish == 'true'`, `needs: [plan, package]`, `ubuntu-24.04`, 15 min,
  permissions `contents: write`, `id-token: write`, `attestations: write`; `env:` `GH_TOKEN: ${{ github.token }}`,
  `GH_REPO: ${{ github.repository }}`, and `VERSION`, `SHA` from `needs.plan.outputs`): checkout the sha
  (`fetch-depth: 0`, `fetch-tags: true`, `persist-credentials: false`); install-action `git-cliff@2.14.2`;
  `git cliff --tag "v$VERSION" --unreleased --strip all > notes.md`; download the five artifacts;
  `package-sums.sh check` against `needs.package.outputs.sums`; `release-assets.sh`; `actions/attest`
  with `subject-path: dist/*`; a step running
  `gh attestation verify "$f" --repo "$GH_REPO" --signer-workflow "$GH_REPO/.github/workflows/nightly.yml"`
  for each of the eight assets; `gh release create "v$VERSION" --target "$SHA" --title "v$VERSION" --notes-file notes.md dist/*`.
  Every step that can fail without side effects runs before the first one with them (pre-flight 10).
- `nightly-state.yml`: bucketkeep's file (D13), `timeout-minutes: 5`; a 404 from `gh api repos/<repo>/actions/workflows/nightly.yml` is a `::notice::nightly.yml is not registered yet` and exit 0, so the first push after the merge cannot turn `main` red (pre-flight 24).

| Test | Assert |
|---|---|
| `plan_is_empty_when_no_tag_exists_on_a_schedule` | `version=`, `publish=false`, exit 0 |
| `plan_is_empty_when_dispatched_without_a_first_version_and_no_tag` | `version=`, `publish=false`, the notice, exit 0 (pre-flight 19) |
| `plan_takes_the_first_version_when_dispatched_with_one_and_no_tag` | `version=0.1.0`, exactly three lines (pre-flight 19) |
| `plan_publishes_nothing_when_dispatched_without_publish` | `publish=false` with `version=0.1.0` |
| `plan_publishes_when_dispatched_with_publish_true` | |
| `plan_publishes_when_a_schedule_finds_a_due_version` | after `feat: x` on a released `v0.1.0`, stub git-cliff `v0.2.0`: `version=0.2.0`, `publish=true` |
| `plan_refuses_the_first_version_when_it_is_one_point_zero` | (renamed; pre-flight 11) |
| `plan_refuses_a_first_version_when_a_tag_exists` | |
| `plan_refuses_when_the_latest_tag_has_no_release` | stub `gh release view` fails `release not found` |
| `plan_is_empty_when_only_docs_commits_follow_the_tag` | git-cliff not called |
| `plan_refuses_when_git_cliff_proposes_one_point_zero` | |
| `plan_is_empty_with_a_warning_on_a_schedule_when_ci_has_not_passed` | stub `gh api` answers `0` |
| `plan_fails_on_a_dispatch_when_ci_has_not_passed` | exit 1 |

- [ ] **Steps 1–4** (`bash scripts/tests/release-plan.test.sh`; `lanekeep check --format agent`; the workflows are exercised for real only after the merge, acceptance I2, which is also the first time GitHub parses `nightly.yml`: `workflow_dispatch` needs the file on the default branch; pre-flight 19).
- [ ] **Step 5:** Commit `ci: release nightly with attested assets once the first version is dispatched`.

### Task 8: Docs — install, uninstall, security, systems, maintainers

**Files:** Create `docs/install.md`, `docs/uninstall.md`, `docs/maintainers.md`. Modify `docs/README.md` (a "Using droidless" list for the new pages, until Task 9 regroups it; pre-flight 21),
`docs/security.md` ("Verifying a release": `SHA256SUMS`, `gh attestation verify <file> --repo fmsouza/droidless --signer-workflow fmsouza/droidless/.github/workflows/nightly.yml`;
"The `test-endpoint` feature": the last sentence becomes D6's three checks; "Unsigned binaries": D5),
`docs/systems.md` (a table of the five archives with the floors of D4, and Windows ARM64 through
emulation), `docs/cloud.md` and `docs/credentials.md` (D15: the option, how to find the ID, the
"known limit" section replaced by what the condition pins and the sentence "keep the pool to droidless's provider" kept, since another provider added to the pool `droidless` would still inherit the grant (`cloud.md:303–310`); and the fix texts they quote, `cloud.md:110,260` and `credentials.md:138`; pre-flight 3, 15), `README.md` (install in three lines,
the docs link), `CHANGELOG.md` (releases are on the Releases page), `CONTRIBUTING.md` ("not released
yet" goes), `SECURITY.md` (the samples are not shipped; D16).

**Rules:** `install.md`: one-line installers for each system, `--prefix`, `DROIDLESS_VERSION`, what
gets written where (D9, D10), the PATH line, the warning about another copy, a manual install from
an archive with `shasum -a 256 -c`/`Get-FileHash` and `gh attestation verify`, a browser download on
macOS (`xattr -d com.apple.quarantine`) and Windows (`Unblock-File`), and D19's sentence about the
first release. `uninstall.md`: the files to remove per system; `install.ps1 -Uninstall`
(`$env:DROIDLESS_UNINSTALL=1; irm … | iex`); what `-Uninstall` removes (the three paths it owns and directories left empty, so a custom prefix's other files stay; pre-flight 6); what stays and how to remove it if wanted: secrets
(`droidless secrets list`, `secrets rm`), the vault and SDK, config, cache, Docker images and packs
(`droidless clean --all`). `maintainers.md`: D2, D3 (the first release's dispatch, the dry run),
what each job does, a failed night, a hand-pushed tag, `nightly-state` (what it may change: a workflow's enabled state, only after `disabled_inactivity`; pre-flight 24).

- [ ] **Step 1:** Write the pages; `just docs` → PASS (every page reachable once Task 9 indexes them; until then add them to `docs/README.md` in a "Using droidless" list).
- [ ] **Step 2:** Commit `docs: install, uninstall, verify and release droidless`.

### Task 9: Docs — the user's path, the acceptance criteria and the program page

**Files:** Create `docs/get-started.md` (install; the first run by the service-account path only: with a Google Cloud login, `cloud bootstrap` or `auth service-account create`, then the Play Console invitation by hand; without one, the Cloud and Console steps by hand, then `auth service-account import`; one sentence that the Console-session path (`auth login`) comes with M6, which has not landed (pre-flight 12); `developer use`; a first `apps list`; where next),
`docs/account.md` (the developer account, the service account and its invitation, `cloud bootstrap`,
`users`; links to credentials, cloud, users), `docs/automate.md` (`--json`, `--no-input`, `--yes`,
the exit code table from the spec, `session`, scripts), `docs/ci.md` (installing a pinned version in
a workflow and verifying it; workload identity with `--github-repository-id`; the two jobs
`run --to check` and `run --from sign`; no secret store in CI), `docs/troubleshooting.md` (by symptom:
not on PATH, another copy first, the Keychain asking after an upgrade, Gatekeeper and SmartScreen,
exit codes 10/20/23/24, `DROIDLESS_NO_SECRET_STORE`, a proxy, where the logs and `--verbose` go),
`docs/acceptance-m10.md`. Modify `docs/README.md` (two groups: "Using droidless" first —
get-started, install, account, listing, build, release, automate, ci, security, systems,
troubleshooting, uninstall and the command pages — then "Working on droidless"; line 3's "not released yet" goes; pre-flight 21), `docs/listing.md`,
`docs/build.md`, `docs/release.md` (a link to get-started; `versions.env`'s new path),
`docs/{setup,docker,cargo,react-native,architecture}.md` (the path; `architecture.md` also its crate graph, which shows `droidless-core → droidless-sys`, and the line that said neither depends on another droidless crate, now "`droidless-sys` depends on no other droidless crate; `droidless-core` depends only on `droidless-sys`"; pre-flight 1), `AGENTS.md` (line 4: "the first release waits on the maintainer", pre-flight 21; "Where does my code
go?" rows: `A Play floor or a pinned version | crates/droidless-core/versions.env, read by versions.rs`;
`The release build, the archives, the installers | scripts/{build-release,package-release,install}.sh, scripts/install.ps1`;
`A licence a crate does not ship | licenses/vendored/ and its line in SOURCES.tsv`;
`The release workflows | .github/workflows/{package,nightly,nightly-state}.yml`;
`A test of a script | scripts/tests/`), the spec (`versions.env`'s path; `cloud bootstrap --github`
takes the repository's ID; the first run's two ways (L714–716), with `auth login`, the session path, marked as coming with M6 (pre-flight 12); the screen lock on Linux and Windows joins "Later"; marked amended by M10),
`docs/superpowers/program.md`.

**Rules:** Every command page keeps examples, the JSON shape and the exit codes. `acceptance-m10.md`:
the scope line, a `# | Criterion | Result` table with I1–I10 and empty results, the steps, "not
checked". `program.md`: M10's row (plan, ledger, state); "Notes for M10" becomes "Done in M10" with a
line per note and where; "Waiting on the owner" gains the M10 acceptance run (I2–I10), the first
release's yes (I5), the samples' Dependabot alerts (D16), and, after the first release, removing
D19's sentence from `docs/install.md`; the `repository_id` item is marked settled by D15.

**The I-criteria:**

- I1. CI green on the pull request: every `package` build and install leg, `scripts` on three
  systems, `hygiene` with `cargo package -p droidless-sys -p droidless-core` (pre-flight 1).
- I2. After the merge, the dry run: `gh workflow run nightly.yml -f first_version=0.1.0` (no
  `publish`). Record: `plan` says `version=0.1.0`, `publish=false`; every `package` leg green;
  `publish` skipped; `gh release list` empty and `git ls-remote --tags origin 'v*'` empty. The
  controller may run this one: it publishes nothing.
- I3. On the owner's Mac: the `package-macos-arm64` artifact of I2's run laid out as a `file://`
  release, installed with `install.sh`; `droidless --version`; `codesign -dv ~/.local/bin/droidless`
  (ad hoc, runtime); a Keychain-backed command asks once and works (`secrets status`).
- I4. **Windows against the real account**: on a Windows machine, the zip of I2's run installed with
  `install.ps1` from a `file://` release; `auth service-account import`, `secrets status`
  (Credential Manager), `apps list`, `tracks list --app <test app>`, `builds list --app <test app>`,
  `live-check` (the hidden command, against the account `developer use` chose). Record each result and anything that differs from
  macOS.
- I5. **Only with the owner's explicit yes:** the first release,
  `gh workflow run nightly.yml -f first_version=0.1.0 -f publish=true`. Record the release, its
  eight assets, and that `v0.1.0` points at the commit `plan` printed.
- I6. After I5, on a clean Linux machine and the owner's Mac:
  `curl -fsSL https://github.com/fmsouza/droidless/releases/latest/download/install.sh | sh`; on
  Windows `irm https://github.com/fmsouza/droidless/releases/latest/download/install.ps1 | iex`;
  `droidless --version` prints `droidless 0.1.0` on each.
- I7. `gh attestation verify <asset> --repo fmsouza/droidless --signer-workflow fmsouza/droidless/.github/workflows/nightly.yml`
  passes for each of the eight assets; a copy with one byte changed fails.
- I8. `scripts/check-release-binary.sh strings` on the binary of each downloaded archive passes (no
  `DROIDLESS_TEST_ENDPOINT`).
- I9. The next scheduled night: `plan` runs and, with no releasable commit since `v0.1.0`, releases
  nothing; record its notice.
- I10. `cloud bootstrap --github <a scratch repository> --github-repository-id <its ID> --dry-run`
  against a scratch project: the provider's condition in the plan names both; for real only with the
  owner's yes, then one workflow run of that repository gets a token (M2's STS question).
- Not checked: Developer ID and Windows code signing (none, D5); Windows ARM64 beyond emulation;
  Linux distributions other than Ubuntu and Alpine; Homebrew and crates.io (D20).

- [ ] **Step 1:** Write the pages; `just check` → PASS (docs links included).
- [ ] **Step 2:** Commit `docs: get started, automate, ci, troubleshooting, and the m10 acceptance criteria`.
- [ ] **Step 3 (after the merge, controller):** run I2 and record its result in the ledger; nothing else from the I-list.

## Self-review notes

- **Spec and roadmap coverage:** `nightly.yml` and `nightly-state.yml` (Task 7); the five archives
  (Tasks 1, 3, 6); `SHA256SUMS` (Task 3); attestation (Task 7); `install.sh` and `install.ps1` that
  check the sums and need no administrator (Tasks 4, 5); licence notices in
  `share/droidless/licenses/` (Tasks 2, 3); the package and install jobs in `ci.yml` (Task 6); the
  full user docs, all twelve pages named by the roadmap (Tasks 8, 9: `listing`, `build`, `release`,
  `security`, `systems` exist and are updated; the other seven are new); the first release (I5, the
  owner's). The four "Settle first" items: D1, D7, D9/D10, D6. The roadmap's acceptance: clean
  machines from `file://` (Task 6's install legs, I3, I4), `gh attestation verify` (Task 7's publish
  job, I7), Windows against the real account (I4).
- **Types:** `Wanted::Github { repository, repository_id }` (0.2) is used only in `droidless-cloud`
  and the CLI's bootstrap; `rename_noreplace` (0.3) only by `fs::rename`. The scripts' interfaces
  (usage lines and exit codes) are defined once in the task that writes them and called by name in
  Tasks 6 and 7: `build-release.sh <version> <target> <out-dir>`, `package-sums.sh one|all|check`,
  `release-assets.sh <version> <dist> [<installers-dir>]`, `verify-release.{sh,ps1} <version> <dist>`,
  `check-release-binary.sh strings|<os> <arch> <binary>`, `release-plan.sh` (env in, three lines out).
- **Review Focus:** each line names its test in its owning task.
- **Proportion:** no script body is written here; the plan gives usage lines, exact messages, the
  pinned values and the tests.
