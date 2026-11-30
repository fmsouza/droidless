# Architecture

droidless is a Cargo workspace. Each crate lives in `crates/droidless-<role>/`. The binary crate
is `droidless-cli`, and it builds the `droidless` command.

## The rule

Dependencies point toward `droidless-core`. Any crate may depend on it, and it depends on no other
droidless crate, not even for tests. `droidless-cli` sits at the outer edge: it parses arguments,
calls the other crates and renders their results, and no crate depends on it.
`droidless-testkit` holds test doubles and is only ever a dev-dependency.

## The crates

The table is the one in [the design](superpowers/specs/2026-11-30-droidless-design.md#workspace).
"Exists" says whether the crate is in the workspace yet.

| Crate | Exists | Role |
|---|---|---|
| `droidless-core` | yes | Errors, stages and exit codes; `Clock`, `Sleeper`, `ProcessRunner`; `Secret`; JSON output; prompts and `--no-input`; the only reader of environment and user config |
| `droidless-sys` | not yet | The only crate with `unsafe`: non-dumpable process, no core dumps, Windows named pipes, the Linux kernel keyring, and the Keychain and Credential Manager calls if no reviewed crate covers them |
| `droidless-http` | not yet | `Transport` trait, the `ureq` transport (never follows a redirect on its own), tracing with redaction, retry and rate limit, paging, resumable and multipart upload |
| `droidless-google-auth` | not yet | Service-account JWT to access token, workload identity federation, Application Default Credentials |
| `droidless-play` | not yet | Play Developer API: generated types, the edit lifecycle, Reporting API, report buckets |
| `droidless-cloud` | not yet | Resource Manager, Service Usage, IAM, Pub/Sub: only what bootstrap needs |
| `droidless-browser` | not yet | Finds the installed Chrome, Chromium or Edge, starts it with a droidless profile, speaks the DevTools protocol over a pipe |
| `droidless-console` | not yet | The web session: `ConsoleTransport`, one module per `[web]` operation, the checklist form of each |
| `droidless-secrets` | not yet | The `SecretStore` trait, the choice of adapter, and the adapters for the macOS Keychain, Windows Credential Manager, the Linux Secret Service and credential helpers |
| `droidless-vault` | not yet | The encrypted file store: the adapter used where the system has no store |
| `droidless-agent` | not yet | The unlock agent of the vault, and its client |
| `droidless-manifest` | not yet | `droidless.yml`, overlays, `play/`: model, reader, writer, validator |
| `droidless-store` | not yet | `store pull`, `push`, the plan and its diff; `provision`; the release pre-flight |
| `droidless-artifact` | not yet | Reads `.aab` and `.apk`: manifest, version, SDK levels, permissions, ABIs, 16 KB alignment, signer certificates |
| `droidless-sign` | not yet | Upload keys, keystores, `jarsigner`, fingerprints, key export |
| `droidless-sdk` | not yet | JDK and Android SDK discovery, `setup`, SDK packs, the Docker image |
| `droidless-build` | not yet | The pipeline stages and the project types |
| `droidless-cli` | yes | Commands only: argument parsing, calling the crates above, rendering |
| `droidless-testkit` | yes | Scripted transport, fake clock, sleeper, process runner and browser, a loopback HTTP server for end-to-end tests |
