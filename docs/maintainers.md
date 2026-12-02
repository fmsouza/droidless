# Releasing droidless (for maintainers)

droidless is released by one workflow, `.github/workflows/nightly.yml`. Nobody pushes a tag and
nobody edits a version: the workflow decides the version from the commits, builds, installs what it
built on clean machines, and only then creates the tag and the release together. This page says how
it works and what to do when it does not.

## How a version is decided

`scripts/release-plan.sh` runs in the `plan` job, on `main`'s HEAD, every night at 03:00 UTC
(`schedule`) and when someone dispatches the workflow.

1. **A releasable commit.** After the latest `v*` tag, at least one commit subject must be
   `feat`, `fix`, `perf` or `revert` (with or without a scope), or have a `!` for a breaking change
   (any type). Otherwise there is no release that night.
2. **The version.** `git cliff --bumped-version`, over `cliff.toml`, from the Conventional Commit
   subjects. The tag's `Cargo.toml` still reads `0.0.0`: the version is stamped into the build only
   (`scripts/stamp-version.sh`), so only the shipped program says it.
3. **CI passed.** `ci.yml` must have passed on a push of that exact commit. A scheduled run that
   finds it has not passed releases nothing and warns. A dispatch is refused.
4. **Versions stay 0.x.** A version with a major above 0 is refused until every milestone is
   accepted.
5. **The tag is new, and the last one was ours.** The plan refuses a latest `v*` tag that has no
   GitHub release (it was pushed by hand), a version not above the latest tag, and a tag of the new
   version that exists already.

Nothing is committed back: no release commit, no pull request. The tag and the release are made
together, at the commit CI tested, with `gh release create v<x.y.z> --target <sha>`.

## The first release

With no `v*` tag, the schedule releases nothing, and says so
(`no v* tag: the first release is dispatched with first_version`). The first release is the
owner's explicit act. Dispatch `nightly.yml` from `main`, with these inputs:

| Input | Meaning |
|---|---|
| `first_version` | The first release's version, `0.x.y` (use `0.1.0`). Used only while no `v*` tag exists; with a tag, it is refused. |
| `publish` | `true` publishes. The default, `false`, is the dry run. |

Do the **dry run** first. It plans, builds the five archives, and installs them on every system
(six legs; Windows runs under both Windows PowerShell 5.1 and PowerShell 7), and skips `publish`.
Wait until `ci.yml`'s push run on `main`'s HEAD has passed: until then the dispatch is refused
(`ci.yml has not passed on <sha>`).

```bash
gh workflow run nightly.yml --ref main -f first_version=0.1.0
```

When the run is green, publish:

```bash
gh workflow run nightly.yml --ref main -f first_version=0.1.0 -f publish=true
```

A dispatch only works from `main`; the `plan` job skips any other ref. After the first release:

- the schedule releases whenever a version is due, with no input;
- remove the sentence that the first release waits on the maintainer from every page that says
  it, with the text around it that sends the reader to a source build:
  - [install](install.md): the bold paragraph at the top and the whole "Build from source"
    section;
  - [get started](get-started.md): the paragraph above the install commands in step 1, whose
    "Once it is out:" goes too;
  - the [README](../README.md): the paragraph above the install commands, the same way;
  - [CI](ci.md): the sentence that no version exists to pin yet;
  - [`AGENTS.md`](../AGENTS.md): that sentence, in its first paragraph.

A dispatch without `first_version` after the first release is a dry run of whatever is due: it
publishes only with `publish: true`.

## What each job does

| Job | What it does |
|---|---|
| `plan` | Runs `release-plan.sh`. Outputs the `version` (empty when nothing is due), the `sha` and `publish`. |
| `package` | `package.yml`, the same workflow `ci.yml` runs on each pull request, with the plan's version and commit. Five `build` legs (Linux x86-64 and arm64 on musl, macOS x86-64 and arm64, Windows x86-64), each reporting the sum of its archive; a `sums` job; six `install` legs that download all five archives, refuse any that is not the one its build leg reported, and install as a user would. |
| `publish` | Runs when `publish` is `true`. The only job that writes. |

`publish` runs every step that can fail without a side effect first: the release notes, the
archives against the sums the build legs reported, the eight assets (five archives, `SHA256SUMS`,
`install.sh`, `install.ps1`), and a check that the tag does not exist. Then it attests the eight
assets (`actions/attest`, SLSA build provenance, signed through Sigstore), verifies each
attestation with `gh attestation verify`, and last runs `gh release create`, which makes the tag
and the release together.

## A failed night

A red run releases nothing. The next night plans again from `main`, so a fix is enough.

- **Before `attest`.** Nothing was written. Fix and run again.
- **After `attest`, before the release.** A failure of the verify step or of `gh release create`
  leaves attestations for assets that were never published. They are harmless: they name archives
  that no release holds. The tag does not exist, because the release creates it, so run again.
- **The release exists but is wrong.** Check the [Releases page](https://github.com/fmsouza/droidless/releases)
  before the next run. The "release tags" ruleset forbids deleting the tag, and the plan refuses a
  latest `v*` tag that has no release, so take both away, in this order:
  1. delete the release: `gh release delete v<x.y.z> --repo fmsouza/droidless`;
  2. disable the "release tags" ruleset (Settings, Rules, Rulesets);
  3. delete the tag: `git push origin :refs/tags/v<x.y.z>`;
  4. enable the ruleset again;
  5. fix `main`, then run again.

  Anyone who installed that release keeps it until they install again.
- **ci.yml has not passed.** The run warns and releases nothing. Fix `main`.
- **An install leg fails.** The archives are not published. The leg's log shows what
  `verify-release.sh` or `verify-release.ps1` saw.

## A hand-pushed tag

`scripts/github-settings.sh` sets a ruleset, "release tags", on `v*`: no tag may be moved or
deleted. It cannot stop creation, because `nightly.yml` creates the tags. A tag pushed by hand has
no release, and the plan refuses:

```text
release-plan: the tag v0.3.0 has no GitHub release: it was not made by nightly.yml — disable the "release tags" ruleset, delete the tag, enable the ruleset
```

Do as it says. The ruleset is the reason the tag cannot be deleted while it is on.

## `nightly-state`

GitHub turns scheduled workflows off in a public repository after 60 days without activity, and
`nightly.yml` would stop releasing without a sound. `nightly-state.yml` runs on every push to
`main` and checks `nightly.yml`'s state through the API.

- It may change one thing: it enables `nightly.yml` again, and only when its state is
  `disabled_inactivity`. A workflow disabled by hand stays disabled.
- It needs the job permission `actions: write` for that, and nothing else.
- Before GitHub has registered a new `nightly.yml`, the lookup answers 404. That is a notice,
  `nightly.yml is not registered yet`, and the job ends green.

## What a release holds

Every archive holds `bin/droidless`, `LICENSE-MIT`, `LICENSE-APACHE`, `README.md`,
`share/droidless/VERSION` and `share/droidless/licenses/`. The notices come from
`scripts/third-party-licenses.py`. The build refuses a program that holds the `test-endpoint`
feature ([security](security.md#the-test-endpoint-feature)). A user checks a release as
[security.md](security.md#verifying-a-release) says.
