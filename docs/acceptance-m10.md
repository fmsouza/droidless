# Milestone 10 acceptance: distribution

Milestone 10: the release archives for five systems, their sums and licence notices, the installers
`install.sh` and `install.ps1`, build provenance, the nightly release and the user docs.

The owner runs these and records each result here in a pull request of its own. **Nothing is
published without the owner's explicit yes (I5).** The commands are in [install](install.md),
[uninstall](uninstall.md), [security](security.md#verifying-a-release) and, for the release side,
[maintainers](maintainers.md). Only I1 runs on every pull request; I2 publishes nothing, so the
controller may run it after the merge. The rest need the owner's machines, account or yes.

| # | Criterion | Result |
|---|---|---|
| I1 | CI green on the pull request: every `package` build and install leg, `scripts` on three systems, `hygiene` with `cargo package -p droidless-sys -p droidless-core`. | Passed 2026-12-02 on [#10](https://github.com/fmsouza/droidless/pull/10): every `package` build and install leg, `scripts` on Linux, macOS and Windows (5.1 and 7), `hygiene`; macOS jobs that got no runner during GitHub's Actions outage were re-run. |
| I2 | After the merge, the dry run: `gh workflow run nightly.yml -f first_version=0.1.0` (no `publish`). Record: `plan` says `version=0.1.0`, `publish=false`; every `package` leg green; `publish` skipped; `gh release list` empty and `git ls-remote --tags origin 'v*'` empty. | Passed 2026-12-02, [run 46979606829](https://github.com/fmsouza/droidless/actions/runs/46979606829) on `93b8ba9`: `plan` printed "dry run: v0.1.0 from 93b8ba9… is built and installed, not published"; all five builds, `sums` and all six install legs green; `publish` skipped; no release and no `v*` tag. Its `package-*` artifacts expire on 2026-12-05 (I3, I4); after that, dispatch the dry run again. |
| I3 | On the owner's Mac: the `package-macos-arm64` artifact of I2's run laid out as a `file://` release, installed with `install.sh`; `droidless --version`; `codesign -dv ~/.local/bin/droidless` (ad hoc, runtime); a Keychain-backed command asks once and works (`secrets status`). | |
| I4 | **Windows against the real account**: on a Windows machine, the zip of I2's run installed with `install.ps1` from a `file://` release; `developer use <id>`, then `auth service-account import`, `secrets status` (Credential Manager), `apps list`, `tracks list --app <test app>`, `builds list --app <test app>`, `live-check` (the hidden command, against the account `developer use` chose). Record each result and anything that differs from macOS. | |
| I5 | **Only with the owner's explicit yes:** the first release, `gh workflow run nightly.yml -f first_version=0.1.0 -f publish=true`. Record the release, its eight assets, and that `v0.1.0` points at the commit `plan` printed. | Passed 2026-12-02 on the owner's yes, [run 46992332814](https://github.com/fmsouza/droidless/actions/runs/46992332814): [v0.1.0](https://github.com/fmsouza/droidless/releases/tag/v0.1.0) with its eight assets (five archives, `SHA256SUMS`, `install.sh`, `install.ps1`); `v0.1.0` points at `1b63f13`, the commit `plan` printed. |
| I6 | After I5, on a clean Linux machine and the owner's Mac: `curl -fsSL https://github.com/fmsouza/droidless/releases/latest/download/install.sh \| sh`; on Windows `irm https://github.com/fmsouza/droidless/releases/latest/download/install.ps1 \| iex`; `droidless --version` prints `droidless 0.1.0` on each. | |
| I7 | `gh attestation verify <asset> --repo fmsouza/droidless --signer-workflow fmsouza/droidless/.github/workflows/nightly.yml` passes for each of the eight assets; a copy with one byte changed fails. | Passed 2026-12-02 on the controller's Mac: `gh attestation verify … --signer-workflow …/nightly.yml` passed for all eight assets; `install.sh` with one byte added was refused. `shasum -a 256 -c SHA256SUMS` passed for all seven files it lists. |
| I8 | `scripts/check-release-binary.sh strings` on the binary of each downloaded archive passes (no `DROIDLESS_TEST_ENDPOINT`). | Passed 2026-12-02: `check-release-binary.sh strings` passed on the binary of each of the five archives. The macOS arm64 binary prints `droidless 0.1.0` and is signed ad hoc with the hardened runtime (`flags=0x10002(adhoc,runtime)`). |
| I9 | The next scheduled night: `plan` runs and, with no releasable commit since `v0.1.0`, releases nothing; record its notice. | |
| I10 | After I5: `cloud bootstrap --github <a scratch repository> --github-repository-id <its ID> --dry-run` against a scratch project: the provider's condition in the plan names both; for real only with the owner's yes, then one workflow run of that repository gets a token (M2's STS question). | |

## Steps

Run from the repository root of an up-to-date `main`, with the GitHub CLI logged in.

1. **I1.** Read the last CI run of the milestone's pull request: every leg of `package / build`
   and `package / install` green, `scripts` green on Linux, macOS and Windows, and `hygiene`'s
   `cargo package -p droidless-sys -p droidless-core --locked` step green.
2. **I2.** Wait until `ci.yml`'s push run on `main`'s HEAD has passed: until then the dispatch is
   refused (`ci.yml has not passed on <sha>`). Then
   `gh workflow run nightly.yml --ref main -f first_version=0.1.0`. When the run ends, read
   the `plan` job's output (`version=0.1.0`, `publish=false`), check every `package` leg is green
   and `publish` was skipped. Then `gh release list --repo fmsouza/droidless` and
   `git ls-remote --tags origin 'v*'`: both print nothing.
3. **I3.** Lay I2's archives out as a release. The `package-*` artifacts of a run expire after
   three days (`retention-days: 3` in `package.yml`), so I3 and I4 need a run of the last three
   days: if I2's have expired, dispatch I2's dry run again (it publishes nothing) and use that run.
   `gh run download <I2's run> -p 'package-*' -D <tmp>` gives one directory per build leg; copy
   the five archives into `<release>/download/v0.1.0/`, then `scripts/release-assets.sh 0.1.0 <release>/download/v0.1.0`, which adds `install.sh`,
   `install.ps1` and `SHA256SUMS`. The Mac installs the `package-macos-arm64` archive:
   `DROIDLESS_VERSION=0.1.0 DROIDLESS_RELEASE_BASE=file://<release> sh <release>/download/v0.1.0/install.sh`.
   `droidless --version`; `codesign -dv ~/.local/bin/droidless`: record the signature
   (`adhoc`) and the flags (`runtime`). `droidless secrets status`: the Keychain asks once; record
   what it asked and that the command answered.
4. **I4.** On a Windows machine, copy the release directory of I3. In PowerShell, as a normal user
   (Windows's default execution policy stops a script file run directly, hence the `Bypass`):
   `$env:DROIDLESS_VERSION = '0.1.0'; $env:DROIDLESS_RELEASE_BASE = 'file:///C:/<release>'; powershell -NoProfile -ExecutionPolicy Bypass -File <release>\download\v0.1.0\install.ps1`.
   Open a new terminal. `droidless developer use <id>` first: the import needs the developer
   account. Then `droidless auth service-account import --file <key.json>`;
   `droidless secrets status` (`credential-manager`); `droidless apps list`;
   `droidless tracks list --app <test app>`; `droidless builds list --app <test app>`;
   `droidless live-check --app <test app>`. Record each result, and anything that differs from the
   same commands on macOS.
5. **I5.** Only after the owner says yes, in writing:
   `gh workflow run nightly.yml --ref main -f first_version=0.1.0 -f publish=true`. Record the
   release's URL, its eight assets (five archives, `SHA256SUMS`, `install.sh`, `install.ps1`), and
   that `git rev-parse v0.1.0^{commit}` equals the commit the `plan` job printed.
6. **I6.** On a clean Linux machine (or a fresh container) and on the owner's Mac:
   `curl -fsSL https://github.com/fmsouza/droidless/releases/latest/download/install.sh | sh`, then
   `droidless --version`. On Windows:
   `irm https://github.com/fmsouza/droidless/releases/latest/download/install.ps1 | iex`, a new
   terminal, then `droidless --version`. Each prints `droidless 0.1.0`.
7. **I7.** `gh release download v0.1.0 --repo fmsouza/droidless -D <dir>`. For each of the eight
   files, `gh attestation verify <file> --repo fmsouza/droidless --signer-workflow fmsouza/droidless/.github/workflows/nightly.yml`:
   each passes. Copy one, change one byte (`printf 'x' | dd of=<copy> bs=1 seek=100 conv=notrunc`),
   and verify the copy: it fails.
8. **I8.** Unpack each archive of I7 and run `scripts/check-release-binary.sh strings <its bin/droidless>`
   (`bin/droidless.exe` for the zip): each passes.
9. **I9.** The morning after I5, read the scheduled run of `nightly.yml`: `plan` ran, set
   `publish=false`, and printed a notice such as `no releasable commit since v0.1.0`. Record the
   notice.
10. **I10.** After I5: the workflow below installs droidless from the latest release. With a
    scratch GitHub repository and a scratch Cloud project:
    `gh api repos/<owner>/<scratch> --jq .id`, then
    `droidless cloud bootstrap --project-id <scratch project> --github <owner>/<scratch> --github-repository-id <id> --dry-run`.
    The plan's provider condition names the repository and the ID. Only with the owner's yes, run
    it without `--dry-run`, add the workflow of [credentials](credentials.md#workload-identity-on-github-actions-no-key)
    to the scratch repository, and run it once: record whether Google's STS gave a token (M2's
    question), and whether a repository name typed in other capitals than GitHub's was accepted.

## Not checked

- Developer ID signing on macOS and code signing on Windows: there is no signing identity (D5).
- Windows on ARM64 beyond running the x64 program under emulation.
- Linux distributions other than Ubuntu and Alpine.
- Homebrew and crates.io (D20).
