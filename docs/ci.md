# droidless in CI

This page puts droidless in a GitHub Actions workflow: install a pinned version and check where it
came from, reach Play with no key at all, build in one job and sign and upload in another. The
same ideas work on any CI system.

## Install a pinned version

Pin the version, so a new release cannot change a build under you. Download the installer, the
sums and your system's archive from that release, check each with `gh attestation verify`, then
install from what you checked. The job needs `attestations: read`, so that `gh` may read the
attestations with the job's token:

```yaml
    permissions:
      contents: read
      attestations: read # gh attestation verify reads droidless's attestations
    steps:
      - name: Install droidless
        env:
          DROIDLESS_VERSION: 0.1.0 # an example: pin a release that exists
          GH_TOKEN: ${{ github.token }}
        run: |
          set -euo pipefail
          dir="$RUNNER_TEMP/droidless-release/download/v$DROIDLESS_VERSION"
          mkdir -p "$dir"
          cd "$dir"
          archive="droidless-$DROIDLESS_VERSION-linux-x86_64.tar.gz"
          gh release download "v$DROIDLESS_VERSION" --repo fmsouza/droidless \
            --pattern install.sh --pattern SHA256SUMS --pattern "$archive"
          for file in install.sh SHA256SUMS "$archive"; do
            gh attestation verify "$file" --repo fmsouza/droidless \
              --signer-workflow fmsouza/droidless/.github/workflows/nightly.yml
          done
          DROIDLESS_RELEASE_BASE="file://$RUNNER_TEMP/droidless-release" sh install.sh
          echo "$HOME/.local/bin" >> "$GITHUB_PATH"
```

- `gh` is on GitHub's runners, and reads the job's token from `GH_TOKEN`. `gh attestation verify`
  passes only for a file built by droidless's own release workflow
  ([verifying a release](security.md#verifying-a-release)). GitHub's attestations API asks for the
  `attestations: read` permission; add it to every job that installs droidless this way.
- `install.sh` checks the archive against `SHA256SUMS` before it installs it, and installs the
  version `DROIDLESS_VERSION` names. With `DROIDLESS_RELEASE_BASE` it reads the files you just
  checked, not the network ([install](install.md#linux-and-macos)).
- On an arm64 runner the archive is `linux-arm64`; on macOS, `macos-arm64` or `macos-x86_64`. On
  Windows, download `install.ps1` and the `windows-x86_64.zip` the same way, verify them, and run
  `install.ps1` with `DROIDLESS_RELEASE_BASE` and `DROIDLESS_ALLOW_ELEVATED=1`: a Windows runner's
  only user is an administrator ([Windows](install.md#windows)).

## Reach Play with workload identity

A job needs no service account key. GitHub signs a short-lived token that names the repository,
and Google trades it for an access token of your service account. Set it up once, from your
machine:

```bash
gh api repos/my-org/my-repo --jq .id
droidless cloud bootstrap --project-id my-project --github my-org/my-repo --github-repository-id 123456789
```

`--github-repository-id` is the number the first command prints. The trust pins the repository's
name and that number, so a repository deleted and made again under the same name is refused
([what the GitHub trust follows](cloud.md#what-the-github-trust-follows)). The command prints two
values. They are not secrets; put them in the workflow:

```yaml
env:
  DROIDLESS_WIF_PROVIDER: projects/123456789012/locations/global/workloadIdentityPools/droidless/providers/github
  DROIDLESS_WIF_SERVICE_ACCOUNT: droidless@my-project.iam.gserviceaccount.com
```

Each job that calls Play needs `permissions: id-token: write`. The full set-up, another CI system,
and a key when you must use one are in [credentials](credentials.md#in-ci).

## No secret store in CI

A CI job never opens a secret store: there is no Keychain to unlock and no one to type a
passphrase. Set `DROIDLESS_NO_SECRET_STORE=1` on the job, and give every secret in its variable or
its `_FILE` variable:

| What | Variables |
|---|---|
| The Play credential | workload identity (above); or `DROIDLESS_SERVICE_ACCOUNT_FILE` |
| The upload key | `DROIDLESS_UPLOAD_KEYSTORE_FILE`, `DROIDLESS_UPLOAD_KEYSTORE_PASSWORD_FILE` ([signing in CI](signing.md#in-ci)) |

Prefer the `_FILE` forms: a file shows in fewer places than a variable. Under
`DROIDLESS_NO_SECRET_STORE=1` a command that would open the store fails, with
`[config] the secret store is closed here (DROIDLESS_NO_SECRET_STORE=1) — give the secret in its NAME or NAME_FILE variable`
(exit 10), so a missing variable cannot fall back to a store by accident. A command that calls Play
and finds no credential in its variables says `[account] there is no API credential …` instead
(exit 20).

## Build in one job, sign and upload in another

Building runs the project's own code: Gradle, its plugins, npm packages. Keep the upload key away
from it. The first job builds and checks, with no key; the second signs and uploads what the first
made:

```bash
droidless run --to check   # prepare, build, check
droidless run --from sign  # sign, upload
```

`run --from sign` reads `.droidless/build/check/`: the checked bundle and its `stage.json`. Hand
that directory from one job to the other as an artifact, never through the repository.

```yaml
name: release
on: workflow_dispatch

permissions:
  contents: read

env:
  DROIDLESS_NO_SECRET_STORE: "1"
  DROIDLESS_NO_INPUT: "1"
  DROIDLESS_WIF_PROVIDER: projects/123456789012/locations/global/workloadIdentityPools/droidless/providers/github
  DROIDLESS_WIF_SERVICE_ACCOUNT: droidless@my-project.iam.gserviceaccount.com

jobs:
  build:
    runs-on: ubuntu-24.04
    timeout-minutes: 60
    permissions:
      contents: read
      attestations: read # the install step verifies the download
      id-token: write # build: next reads Play for the version code
    steps:
      - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1
        with:
          persist-credentials: false
      # Install droidless as above, with its GH_TOKEN.
      - name: Build and check
        run: droidless run --to check
      - uses: actions/upload-artifact@cf430e030ddbb5b0abf93d22962f4752f3646cd9 # v7.0.2
        with:
          name: checked
          path: .droidless/build/check/
          include-hidden-files: true
          if-no-files-found: error

  release:
    needs: build
    runs-on: ubuntu-24.04
    timeout-minutes: 30
    environment: play # holds the upload key; add required reviewers if you want a person to approve
    permissions:
      contents: read
      attestations: read # the install step verifies the download
      id-token: write
    steps:
      - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1
        with:
          persist-credentials: false
      # Install droidless as above, with its GH_TOKEN.
      - uses: actions/download-artifact@9000827ccba6bdab643e8b6fd33ac0654aef8333 # v8.0.2
        with:
          name: checked
          path: .droidless/build/check
      - name: Sign and upload
        env:
          KEYSTORE: ${{ secrets.UPLOAD_KEYSTORE_BASE64 }}
          KEYSTORE_PASSWORD: ${{ secrets.UPLOAD_KEYSTORE_PASSWORD }}
        run: |
          set -euo pipefail
          umask 077
          printf '%s' "$KEYSTORE" | base64 -d > "$RUNNER_TEMP/upload.jks"
          printf '%s' "$KEYSTORE_PASSWORD" > "$RUNNER_TEMP/upload.pass"
          export DROIDLESS_UPLOAD_KEYSTORE_FILE="$RUNNER_TEMP/upload.jks"
          export DROIDLESS_UPLOAD_KEYSTORE_PASSWORD_FILE="$RUNNER_TEMP/upload.pass"
          droidless run --from sign
          rm -f "$RUNNER_TEMP/upload.jks" "$RUNNER_TEMP/upload.pass"
```

- The build job needs an Android SDK and a JDK; see [setup](setup.md) for how droidless finds them,
  and [Docker](docker.md) to build in containers instead. The licences of Google's SDK are yours
  to accept.
- `build: next` in `droidless.yml` (the default) reads Play for the version code, so the build job
  reaches Play too. With `--version-code` or a fixed `build:` it does not, and needs no
  `id-token: write`.
- The build goes to the internal track unless `--track` or `release.track` of `droidless.yml`
  says another ([run](build.md#run)).
- A failure prints the stage to resume from, such as `then run droidless run --from sign`. A bundle
  Play already holds is not sent again, so running the second job again is safe.
- A file name such as `upload.jks` is an example; any private path under `$RUNNER_TEMP` works.

## Fail on warnings

A warning is only a line in a job log. For a project that ships from CI, set `checks.strict: true`
in `droidless.yml` (or pass `--strict`), so a bundle that fails the 16 KB rule or targets an API
below Play's floor stops the job. See [strict checks](release.md#strict-checks).

## Read the result

Add `--json` to any command for one document on standard output, and read the exit code: see
[automate](automate.md). In a workflow, a step fails on any code but 0.
