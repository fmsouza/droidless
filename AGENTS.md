# droidless — agent guide

A Rust command-line tool for the whole life of an Android app on Google Play: setup, the listing
as files, build and sign, testing tracks, release.
Spec: `docs/superpowers/specs/2026-11-30-droidless-design.md`. Architecture: `docs/architecture.md`.

**Starting or resuming work on the build itself?** Read `docs/superpowers/program.md` first: the
goal, the owner's standing instructions, how milestones run, which one is in progress, and how to
pick it up after a crashed session from its ledger in `docs/superpowers/ledgers/`.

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
| An OS call that needs `unsafe` | `crates/droidless-sys/src/{unix,linux,macos,windows}.rs` |
| A store adapter | `crates/droidless-secrets/src/<name>.rs`; its test must run `contract::run`, checked by that test and review |
| The encrypted vault | `crates/droidless-vault/src/` |
| The unlock agent and its client | `crates/droidless-agent/src/` |
| A command | `crates/droidless-cli/src/commands/<name>.rs`, its arguments in `cli.rs`, and a line in `registry.rs` |
| A key of the user config | `crates/droidless-core/src/config.rs`, and its row in `docs/config.md` |
| A file access | `crates/droidless-core/src/fs.rs` (`droidless_core::fs`) |
| An HTTP call: the transport, retry, tracing, paging, the allowed hosts | `crates/droidless-http/src/` (`Transport`) |
| A token source or the choice of API credential | `crates/droidless-google-auth/src/` |
| A call to Google Cloud: project, services, IAM | `crates/droidless-cloud/src/` |
| A Pub/Sub call: the topic and its policy for `notifications setup` | `crates/droidless-cloud/src/pubsub.rs` |
| A Play Developer API call, a path segment, a wire enum or a secret in a body | `crates/droidless-play/src/{call,wire}.rs` |
| Sending a Play call: its answer, pages, an upload, a download; the Reporting API | `crates/droidless-play/src/{client,reporting}.rs` (`Play`) |
| A command's transport, API credential, Play client or `--app` | `crates/droidless-cli/src/context/api.rs` |
| The `play/` files, `droidless.yml`, the validator | `crates/droidless-manifest/src/` |
| Play's side of the listing, the plan, push and pull | `crates/droidless-store/src/` |
| How the discovery document becomes Rust (names, types, request builders) | `crates/droidless-play-gen/src/` |
| A scripted response, or the loopback server | `crates/droidless-testkit/src/{transport,loopback}.rs` |
| A command's test home (its config, store, transport and answers) | `Home` in `crates/droidless-cli/src/home_test.rs`; a Play command's: `with_play`, `edit`, `answer`, `empty`, `calls` |
| A Play API call | A generated function sent by `Play` (`crates/droidless-play/src/`) |
| The generator | `crates/droidless-play-gen/src/` |
| Reading an `.aab` or `.apk`: ZIP, binary manifest, ELF, signer, certificate | `crates/droidless-artifact/src/` |
| Finding the Android SDK and the JDK, installing SDK packages, and `local.properties` against the SDK | `crates/droidless-sdk/src/` |
| Docker, the image, the SDK pack | `crates/droidless-sdk/src/{docker,pack}.rs` |
| The build and sign containers | `crates/droidless-build/src/container.rs` |
| The upload key, its short-lived keystore file, `keytool` and `jarsigner` | `crates/droidless-sign/src/` |
| The build stages and their directory, the Gradle init script, the Gradle command, the checks on its bundle | `crates/droidless-build/src/` |
| A version code, release notes, a rollout change, the pre-flight, provision | `crates/droidless-store/src/` |
| A project type's prepare and build steps | `crates/droidless-build/src/{steps,layout,node,tauri,cargo}.rs` |
| The work copy of an overlay | `crates/droidless-build/src/workcopy.rs` |
| The overlay file | `crates/droidless-manifest/src/overlay.rs` |
| The Gradle shell's wrapper | `crates/droidless-build/shell/` |
| Removing a file when killed | `crates/droidless-sys/src/cleanup.rs` |
| A Play floor or a pinned version | `crates/droidless-core/versions.env`, read by `versions.rs` |
| A vendored definition | `crates/droidless-artifact/proto/`, with its line in `SOURCES.txt` |
| The release build, the archives, the installers | `scripts/{build-release,package-release,install}.sh`, `scripts/install.ps1` |
| A licence a crate does not ship | `licenses/vendored/` and its line in `SOURCES.tsv` |
| The release workflows | `.github/workflows/{package,nightly,nightly-state}.yml` |
| A test of a script | `scripts/tests/` |
| The catalog files: `play/products/` and `play/subscriptions/` | `crates/droidless-manifest/src/catalog.rs` |
| The catalog plan: compare, push and pull of products and subscriptions | `crates/droidless-store/src/catalog/` |
| The report bucket: its Cloud Storage reads | `crates/droidless-play/src/bucket.rs` |
| A Reporting API call | A generated function under `crates/droidless-play/src/generated/reporting/` |
| Finding a browser, launching it, the DevTools pipe, `Page` | `crates/droidless-browser/src/` |
| The Console: its reads, its forms, the session; one module per operation | `crates/droidless-console/src/` |
| A fake page (feature `testing`) | `ScriptedPage` in `crates/droidless-browser/src/fake.rs` |
| A fake Console (feature `testing`) | `ScriptedConsole` in `crates/droidless-console/src/fake.rs` |
| A Console answer built for a test (feature `testing`) | `crates/droidless-console/src/answers.rs` |
| A `[web]` operation: its read, its write, its probe | `crates/droidless-console/src/ops/<name>.rs` (`Operation`) |
| The Console's parts of the store plan: `WebParts`, `WebState`, `WebChange`, the steps by hand | `crates/droidless-store/src/web_parts.rs`; the Console's side in `crates/droidless-console/src/web_parts.rs` |
| The checklist of a `[web]` step | `crates/droidless-store/src/{web,declarations}.rs` (`WebStep`) |
| Anything under `generated/` | Never by hand: `just gen-api` writes it from `api/androidpublisher-v3.json` and `api/playdeveloperreporting-v1beta1.json` |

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
   `println!` or `eprintln!` outside tests, and the standard streams open only in `main`, and in
   `process.rs` to hand droidless's stderr to a child, `Streams::Stderr`.
   (clippy; lanekeep `no-restricted-calls`.)
6. **Secrets are `droidless_core::Secret` and never come from argv.** A field named like a secret,
   password, passphrase, token, cookie, data key, API key, private key, keystore or credential must
   be a `Secret`; no option is named like one. (lanekeep `secret-fields`; the test in `cli_test.rs`.)
7. **Time, sleep, processes and the environment go through their seams.** `Clock`, `Sleeper`,
   `ProcessRunner`, `env.rs`. Measure a span by subtracting two `Clock::monotonic` readings, never
   with `.elapsed()`. Do not import around a restricted call or hide it in a macro.
   (lanekeep `no-restricted-calls`, `droidless/restricted-imports`, `droidless/restricted-macro-calls`,
   `droidless/restricted-methods`.)
8. **Every error is `[stage] cause — fix`**, with an exit code from the table in the spec.
   (`error_test.rs`.)
9. **Pinned actions.** Every `uses:` is a 40-character SHA with the tag in a comment.
   (lanekeep `actions-pinned`.)
10. **Conventional commits.** The pull request title is the history. (`committed`.)
11. **Every command is registered as prompting or not** in `registry.rs`. (`registry_test.rs`.)
12. **Files go through `droidless_core::fs`**, which refuses symlinks and writes atomically.
    (lanekeep `no-restricted-calls` and `droidless/restricted-imports` on `std::fs`;
    `droidless/restricted-methods` on `Path`'s own `exists`, `metadata`, `read_dir` and the like.)
13. **HTTP only through `droidless-http`; no test reaches the network.** A request goes through its
    `Transport`; a test scripts it (`ScriptedTransport`) or aims it at the loopback server.
    (lanekeep `http-confined`, `no-restricted-calls`.)
14. **Generated code is never edited by hand.** Everything under
    `crates/droidless-play/src/generated/` is written by `just gen-api` from `api/androidpublisher-v3.json`
    and `api/playdeveloperreporting-v1beta1.json`.
    (`just gen-api-check`, lanekeep `generated-header`.)
15. **The Console stays in its two crates.** Console hosts (`clients6.google.com`, `play.google.com/console`)
    and DevTools method names (`Runtime.evaluate`, `Input.dispatchMouseEvent`, `Target.attachToTarget`)
    appear in strings only in `droidless-browser` and `droidless-console`; `play.google.com/console` alone
    may stay in a checklist link (`store/src/web.rs`, `cloud/src/checklist.rs`, `*_test.rs`). No string
    names `leafblower` or `botguard`, and `droidless-console` selects no element by its text
    (`:contains(`, `innerText ==`). (lanekeep `console-confined`.)

## Commands

```bash
just check                         # everything CI runs
just setup                         # install the git hooks
just gen-api                       # regenerate the Play API code from the pin
cargo nextest run -p droidless-core   # one crate's tests
lanekeep check --format agent      # architecture rules
```
