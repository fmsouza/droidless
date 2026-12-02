# Contributing

droidless is developed on GitHub, in [fmsouza/droidless](https://github.com/fmsouza/droidless),
through pull requests. [AGENTS.md](AGENTS.md) is the short guide to where
code goes and the rules every change follows; coding agents read it too.

## Setup

- Rust is pinned by `rust-toolchain.toml`.
- Tools: [just](https://just.systems), [lefthook](https://lefthook.dev),
  [lanekeep](https://github.com/fmsouza/lanekeep), [typos](https://github.com/crate-ci/typos),
  [committed](https://github.com/crate-ci/committed),
  [cargo-nextest](https://nexte.st), [cargo-deny](https://github.com/EmbarkStudios/cargo-deny),
  [cargo-machete](https://github.com/bnjbvr/cargo-machete), Python 3 (the doc-link check and the
  release scripts) and [git-cliff](https://git-cliff.org) (versions and release notes).
- For the release scripts under `scripts/`: [ShellCheck](https://www.shellcheck.net), which
  `just test-scripts` runs when it is installed and CI always runs, and dash, a strict POSIX shell
  to run `sh` scripts under (`apt-get install shellcheck dash`; `brew install shellcheck dash`).
  `just test-scripts` runs every `scripts/tests/*.test.sh`; each prints `ok <name>` or
  `FAIL <name>: <why>`. The scripts and their tests run on bash 3.2, macOS's own.
- For the Windows installer: PowerShell. `scripts/tests/install.test.ps1` runs under Windows
  PowerShell 5.1 and PowerShell 7 (`powershell -NoProfile -File scripts/tests/install.test.ps1`,
  then `pwsh` alike); elsewhere `pwsh` runs only the cases that need no Windows. The cases that
  change your user `Path` run only with `DROIDLESS_TEST_REAL_PATH=1` and put it back; CI's
  Windows legs set it. Every `.ps1` is ASCII only, because Windows PowerShell 5.1 reads a file
  without a BOM as ANSI.
- `just setup` installs the git hooks. `just check` runs everything CI runs.

## How we work

1. **Test first.** Write the failing test, watch it fail for the right reason, then make it
   pass. Every behaviour has a test.
2. **Test shape.** Names read `outcome_when_condition`. Bodies are sectioned `// Arrange`,
   `// Act`, `// Assert`. Unit tests live in a sibling `<name>_test.rs`.
3. **Reviewed dependencies only.** Declare an external crate once, in the root
   `[workspace.dependencies]`, with a comment saying why, and add it to
   `lanekeep/rules/approved-dependencies.rule.ts`.
4. **No panics.** No `unwrap`, `expect`, `panic!` or `println!` outside tests. Return a
   `droidless_core::Error`; print through `Ui`.
5. **Secrets are `Secret`,** and never come from argv.
6. **Seams.** Time comes from a `Clock`, sleeping goes through a `Sleeper`, processes through a
   `ProcessRunner`, and the environment is read in `env.rs` only.
7. **Errors read `[stage] cause — fix`.**

## Tests

- Tests pass as root and as a regular user, under any umask and any locale, and run in parallel.
  A test never depends on the order of other tests, on a shared file, or on a fixed port.
- CI uses no Google secret. A test that needs a Google account is not part of `just check`.
- Never commit a file of Google's SDK, or a capture of Google Play Console traffic.

## Branches, commits and pull requests

- Work on a branch of your own and open a pull request against `main`. Pull requests are merged
  by squash only, so the **title** is what ends up in the history.
- Commit subjects and pull request titles are
  [Conventional Commits](https://www.conventionalcommits.org) (`feat(core): …`,
  `fix(cli): …`), lowercase and imperative, at most 72 characters. `committed` checks them.
- Versions and release notes are computed from those titles with git-cliff, and the nightly
  workflow releases them ([how](docs/maintainers.md)).
- Run `just check` before you push.

## Documentation

The root [README](README.md) is for a newcomer. Everything else is under `docs/`, and
[docs/README.md](docs/README.md) is the index: every page is reached from it, and `just docs`
checks that and every relative link. An instruction is in one place, and other pages link to it.
What is planned is marked so, or left out.

## Security

Report a vulnerability privately, as [SECURITY.md](SECURITY.md) says.

## Licence

By contributing you agree that your contribution is released under either the
[Apache License, Version 2.0](LICENSE-APACHE) or the [MIT license](LICENSE-MIT), at the option of
the user.
