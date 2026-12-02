# Security

## Reporting a vulnerability

Please report privately through
[GitHub's private vulnerability reporting](https://github.com/fmsouza/droidless/security/advisories/new).
Do not open a public issue. You will get an answer within a week.

## What droidless protects, and how

| Asset | Protection |
|---|---|
| Credentials | Held in `Secret`: it never prints its bytes. A secret never comes from argv, and a test fails the build if an option is named like one. |
| The environment | Read in one place, `crates/droidless-core/src/env.rs`. Child processes start with a scrubbed environment. |
| Errors and output | Results go to stdout and messages to stderr. Errors name a stage, a cause and a fix, never a secret. |
| Destructive commands | They ask first. Without a terminal they are refused unless `--yes` is given. |

## Supply chain

- Third-party crates only from a reviewed list, declared once in the workspace and enforced by
  lanekeep. `cargo deny` checks the full graph for advisories, licences and sources.
- `unsafe_code` is forbidden in the workspace; it is allowed only in `droidless-sys`.
- Production code may not `unwrap`, `expect` or `panic!` (clippy-enforced).
- Every GitHub Action is pinned to a full commit SHA.

## The samples

The sample apps under `samples/` are not shipped: no release holds them, and no installer
installs them. They pin the versions of the libraries they demonstrate, so the dependency alerts
GitHub raises on their manifests are about example code that nobody receives.

## Releases

A release's archives are listed in `SHA256SUMS`, and each asset has a build attestation. How to
check them is in [docs/security.md](docs/security.md#verifying-a-release).

## Google software

droidless contains and distributes no Android SDK and no other Google software.
