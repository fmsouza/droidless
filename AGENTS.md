# droidless — agent guide

A Rust command-line tool for the whole life of an Android app on Google Play: setup, the listing
as files, build and sign, testing tracks, release. It is not released yet.
Spec: `docs/superpowers/specs/2026-11-30-droidless-design.md`. Architecture: `docs/architecture.md`.

## Where does my code go?

| I am adding… | Path |
|---|---|
| An error, its stage or its exit code | `crates/droidless-core/src/error.rs` |
| A credential or anything secret | `crates/droidless-core/src/secret.rs` (`Secret`) |
| A read of the environment | `crates/droidless-core/src/env.rs` (the only reader) |
| A read of the time, or a sleep | `crates/droidless-core/src/time.rs` (`Clock`, `Sleeper`) |
| A child process | `crates/droidless-core/src/process.rs` (`ProcessRunner`) |
| Output: a result, a message, a `--json` document | `crates/droidless-core/src/output.rs` (`Ui`) |
| A question to the user, `--yes`, `--no-input` | `crates/droidless-core/src/interaction.rs` |
| A shared option or a command's arguments | `crates/droidless-cli/src/cli.rs` |
| Parsing, dispatch, exit codes | `crates/droidless-cli/src/app.rs`; `main.rs` only enters |
| A test of the built binary | `crates/droidless-cli/tests/cli.rs` |
| A fake clock, sleeper or process runner | `crates/droidless-testkit/src/{clock,sleeper,process}.rs` |
| A unit test | the sibling `<name>_test.rs` of the file it tests |

Other crates are planned in `docs/architecture.md`; add one only when a plan says so.

## Golden rules (each has an enforcer)

1. **TDD, red then green.** Write the failing test, watch it fail, then implement. (Review.)
2. **Test shape.** `outcome_when_condition` names; `// Arrange`, `// Act`, `// Assert` sections;
   unit tests in a sibling `*_test.rs`. (lanekeep `test-naming`, `test-aaa`.)
3. **Reviewed dependencies.** Declare a crate once in `[workspace.dependencies]` with a comment
   saying why, and list it in `lanekeep/rules/approved-dependencies.rule.ts`.
   (lanekeep `approved-dependencies`.)
4. **No `unsafe` outside `droidless-sys`.** (Workspace lint `unsafe_code`, lanekeep `unsafe-confined`.)
5. **No panics, no printing outside `Ui`.** No `unwrap`, `expect`, `panic!`, `todo!`, `dbg!`,
   `println!` or `eprintln!` outside tests, and the standard streams open only in `main`.
   (clippy; lanekeep `no-restricted-calls`.)
6. **Secrets are `droidless_core::Secret` and never come from argv.** A field named like a key,
   token or password must be a `Secret`; no option is named like one.
   (lanekeep `secret-fields`; the test in `cli_test.rs`.)
7. **Time, sleep, processes and the environment go through their seams.** `Clock`, `Sleeper`,
   `ProcessRunner`, `env.rs`. Do not import around a restricted call or hide it in a macro.
   (lanekeep `no-restricted-calls`, `droidless/restricted-imports`, `droidless/restricted-macro-calls`.)
8. **Every error is `[stage] cause — fix`**, with an exit code from the table in the spec.
   (`error_test.rs`.)
9. **Pinned actions.** Every `uses:` is a 40-character SHA with the tag in a comment.
   (lanekeep `actions-pinned`.)
10. **Conventional commits.** The pull request title is the history. (`committed`.)

## Commands

```bash
just check                         # everything CI runs
just setup                         # install the git hooks
cargo nextest run -p droidless-core   # one crate's tests
lanekeep check --format agent      # architecture rules
```
