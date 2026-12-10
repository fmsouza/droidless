# Architecture

droidless is a Cargo workspace. Each crate lives in `crates/droidless-<role>/`. The binary crate
is `droidless-cli`, and it builds the `droidless` command.

## The rule

Dependencies point toward `droidless-core`. Any crate may depend on it, and it depends only on
`droidless-sys`, for its tests too:

```text
droidless-core → droidless-sys
```

`droidless-core`'s `fs::rename` needs a rename that never replaces its target, which only an OS call
gives, and `unsafe` stays in `droidless-sys` (M10). `droidless-cli` sits at the outer edge: it
parses arguments, calls the other crates and renders their results, and no crate depends on it.
`droidless-testkit` holds test doubles and is only ever a dev-dependency.

The secret store adds this line, from the outside in:

```text
droidless-cli → droidless-agent → droidless-vault → droidless-secrets → droidless-core
                       └→ droidless-sys                   (also → sys, on Linux and Windows)
```

`droidless-cli` also uses `droidless-secrets`, `droidless-vault` and `droidless-sys` directly.
`droidless-sys` depends on no other droidless crate; `droidless-core` depends only on
`droidless-sys`. The vault is the only adapter outside `droidless-secrets`, so that the trait and the
choice of store need no cryptography.

The Google credentials add this one:

```text
droidless-cli → droidless-cloud → droidless-google-auth → droidless-http → droidless-core
```

`droidless-cli` also uses `droidless-google-auth` and `droidless-http` directly. Only
`droidless-http` links a TLS or HTTP crate; every request in droidless goes through its `Transport`.

The Play Developer API adds this one:

```text
droidless-cli → droidless-play → droidless-http → droidless-core
```

`droidless-play` also uses `droidless-google-auth` for its credential. `droidless-play-gen` is
not on any line: it depends on `droidless-core` and `droidless-http` only, and nothing depends on
it. It writes the files under `crates/droidless-play/src/generated/`, the Reporting API's under
`generated/reporting/` ([how](generated-api.md)); `droidless-play` never sees it.

The listing as files adds this one ([the listing](listing.md)):

```text
droidless-cli → droidless-store → droidless-play → droidless-http → droidless-core
                      └→ droidless-manifest → droidless-core
```

`droidless-manifest` reads and checks `droidless.yml` and `play/`, and never depends on
`droidless-play`. `droidless-store` compares `play/` with what Play holds, and sends or pulls the
difference. `droidless-cli` also uses `droidless-manifest` directly.

Releases add a crate under the store ([releases](release.md)):

```text
droidless-store → droidless-artifact → droidless-core
```

`droidless-artifact` reads an `.aab`: ZIP, manifest, ELF and signer. It reads files only, so it
never depends on `droidless-play` or `droidless-http`. `droidless-store` uses it for the version
codes, the release commands and the pre-flight, and `droidless-cli` uses it to read the bundle
before any token is made. The store also holds the model of [`provision`](provision.md).

Building and signing add three crates beside the store ([build](build.md), [setup](setup.md),
[signing](signing.md)):

```text
droidless-cli → droidless-build → droidless-sdk → droidless-http → droidless-core
                      └→ droidless-artifact → droidless-core
droidless-cli → droidless-sign → droidless-secrets → droidless-core
                      ├→ droidless-artifact → droidless-core
                      └→ droidless-sys
```

`droidless-sdk` finds the SDK and the JDK, installs SDK packages, and holds Docker's side of
`--docker`: finding the daemon, droidless's build image and the SDK pack volume ([docker](docker.md)); it goes to the network only
through `droidless-http`, and reads the project's build file and `local.properties`. It also depends
on `droidless-artifact`, for the zip reader that unpacks the command-line tools. `droidless-build`
holds the stages and their directory, the init script, the Gradle command, the checks on the
bundle Gradle made, and the build and sign containers. `droidless-sign` holds the upload key, its short-lived keystore file, `keytool`
and `jarsigner`, and finds the key through `droidless-secrets`. `droidless-cli` uses all three, and
none of them depends on `droidless-cli`. In `droidless-sys`, `cleanup.rs` has the one call that
removes a keystore file when droidless is killed.

Two system stores go through a reviewed crate, not through `unsafe` of ours: the Linux kernel
keyring through `linux-keyutils` (in `droidless-agent`), and the macOS Keychain through
`security-framework` (in `droidless-secrets`). The Windows Credential Manager and the named pipes
are `droidless-sys`, which has no such crate to lean on.

The Play Console session adds this one ([the Console steps](console.md)):

```text
droidless-cli → droidless-console → droidless-browser → droidless-core
                      └→ droidless-store, droidless-manifest
```

`droidless-browser` knows browsers and the DevTools pipe, and nothing of the Console. Only
`droidless-browser` and `droidless-console` may spell a Console host or a DevTools method (lanekeep
`console-confined`). `droidless-store` holds the plan of the Console's parts through the trait
`WebParts`, and never names a host or a form; `droidless-console` implements it. The pipe's file
descriptors are handed to the browser through `ProcessRunner` in `droidless-core`.

## The crates

The table is the one in [the design](superpowers/specs/2026-11-30-droidless-design.md#workspace).
"Exists" says whether the crate is in the workspace yet.

| Crate | Exists | Role |
|---|---|---|
| `droidless-core` | yes | Errors, stages and exit codes; `Clock`, `Sleeper`, `ProcessRunner`; `Secret`; JSON output; prompts and `--no-input`; the only reader of environment and user config; Play's floors and the SDK pins from `crates/droidless-core/versions.env`, inside the crate so that it packages |
| `droidless-sys` | yes | The only crate with `unsafe`: non-dumpable process, no core dumps, the process at the other end of a socket, children in their own session, the time the machine has been awake, the screen lock, the Windows Credential Manager and named pipes |
| `droidless-http` | yes | `Transport` trait, the `ureq` transport (never follows a redirect on its own), the allowed hosts, tracing with redaction, retry, paging, Google's error bodies, multipart and resumable upload; planned: rate limit |
| `droidless-google-auth` | yes | Service-account JWT to access token, workload identity federation, Application Default Credentials |
| `droidless-play` | yes | Play Developer API and Play Developer Reporting API: generated types and calls, the [edit lifecycle](edits.md), prices as text, and the Cloud Storage reads of the [report bucket](reports.md) (`bucket.rs`) |
| `droidless-play-gen` | yes | A developer tool, never in the shipped binary (`publish = false`): turns the two pinned discovery documents, androidpublisher and playdeveloperreporting, into `droidless-play`'s generated code ([how](generated-api.md)). Besides `droidless-cli` it alone opens the standard streams and reads its arguments; lanekeep's carve-outs name its `main.rs` only |
| `droidless-cloud` | yes | Resource Manager, Service Usage, IAM, Pub/Sub: the bootstrap's plan and apply, the Play invitation step, and the topic of [`notifications setup`](notifications.md) (`pubsub.rs`) |
| `droidless-browser` | yes | Finds the installed Chrome, Chromium, Edge or Brave, starts it on droidless's profile (visible for a sign-in, else headless with a DevTools pipe), speaks the DevTools protocol over that pipe (`Page`); `ScriptedPage`, a fake page, behind the feature `testing` |
| `droidless-console` | yes | The [Play Console session](console.md): `Session` (the profile and the developer accounts it reaches), `Console` (reads inside the page, forms, the wait for a save), `Operation` with one module per `[web]` operation under `ops/` (its read, its write, its probe), `ConsoleWebParts` for the store; `ScriptedConsole` and the Console's answers for tests behind the feature `testing` |
| `droidless-secrets` | yes | The `SecretStore` trait, the choice of adapter, and the adapters for the macOS Keychain, Windows Credential Manager, the Linux Secret Service and credential helpers |
| `droidless-vault` | yes | The encrypted file store: the adapter used where the system has no store |
| `droidless-agent` | yes | The unlock agent of the vault, and its client |
| `droidless-manifest` | yes | `droidless.yml`, `play/`: model, reader, validator; [overlays](overlays.md) (`overlay.rs`), and the project types' keys: `type`, `env`, `prepare`, `cargo` (`project.rs`) |
| `droidless-store` | yes | `store pull`, `push`, the plan and its diff; version codes, release notes, bundle upload, rollout changes, the release pre-flight and `submit`; `provision`'s plan and apply |
| `droidless-artifact` | yes | Reads an `.aab` or an `.apk`: manifest, version, SDK levels, permissions, ABIs, 16 KB alignment, signer certificate |
| `droidless-sign` | yes | The upload key, its short-lived keystore file, `keytool` and `jarsigner`, certificate fingerprints, key export |
| `droidless-sdk` | yes | JDK and Android SDK discovery, what a project needs, the download and `sdkmanager`; Docker, droidless's build image, its node and rust kits and the SDK pack (`docker.rs`, `pack.rs`) |
| `droidless-build` | yes | The pipeline stages and their directory, the Gradle init script and command, the checks on what Gradle made, the build, tool and sign containers (`container.rs`); each project type's Gradle project and prepare steps (`layout.rs`, `steps.rs`, `node.rs`, `tauri.rs`, `cargo.rs` with the shell's wrapper in `shell/`), the tools they need (`tools.rs`) and an overlay's work copy (`workcopy.rs`) |
| `droidless-cli` | yes | Commands only: argument parsing, calling the crates above, rendering |
| `droidless-testkit` | yes | Scripted transport, fake clock, sleeper and process runner, a loopback HTTP server for end-to-end tests. The fake page and the fake Console live in their own crates, behind `testing` |

## Child processes

Every program droidless starts goes through `ProcessRunner`
(`crates/droidless-core/src/process.rs`), with an `EnvPolicy` that says what of droidless's own
environment it receives, and `Streams` that say where its standard streams go.

| `EnvPolicy` | The child gets | Who uses it |
|---|---|---|
| `Tool` (the default) | The parent's variables minus secrets (`DROIDLESS_*`, Google and CI credentials, the names the command scrubs and their `_FILE` twins), the command's own, and `DROIDLESS_NO_SECRET_STORE=1` | Tools droidless drives: `gradlew`, `keytool`, `jarsigner`, `sdkmanager` |
| `Only(names)` | As `Tool`, but only the named variables (a trailing `*` makes a prefix) | The credential helper |
| `Trusted` | The parent's variables as they are, then the command's own | `droidless session`: the user's own script |
| `Empty` | Exactly the command's own variables | Starting the unlock agent |

| `Streams` | Where they go | Who uses it |
|---|---|---|
| `Captured` (the default) | Stdout and stderr are collected into the `Output`; stdin is the null device | Tools and the credential helper |
| `Inherited` | The child shares droidless's stdin, stdout and stderr | `droidless session`, and `sdkmanager` when you answer its licences at a terminal |
| `Null` | All three are the null device | Starting the unlock agent |
| `Stderr` | Stdin is the null device, or the bytes the command carries; stdout and stderr both go to droidless's stderr, so `--json` keeps stdout | `gradlew`, `sdkmanager` under `--accept-licenses`, `keytool` and `jarsigner` |

A further mode, `Piped`, with `Child::take_stdout` and `take_stdin`, is planned for the milestones
that stream a child's output. It does not exist yet. The browser of the
[Play Console session](console.md) is started by `spawn_with_devtools_pipe` instead: the child gets the
DevTools pipe on its file descriptors 3 and 4 (`droidless-sys`'s `devtools_fds`), and killing it
ends the helpers it started in its group. On Windows that call is refused (exit 24) until milestone 6b.
