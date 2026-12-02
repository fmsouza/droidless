#!/usr/bin/env bash
# What tonight's nightly.yml releases, if anything (M10 D2, D3). Run in a full checkout of main:
#   EVENT=<schedule|workflow_dispatch> FIRST_VERSION=<x.y.z or empty> PUBLISH=<true|false or empty> \
#   GH_REPO=<owner/repo> scripts/release-plan.sh >> "$GITHUB_OUTPUT"
# Prints exactly three lines on stdout, `version=<x.y.z or empty>`, `sha=<HEAD>`, `publish=<true|false>`;
# says why on stderr, as ::notice:: and ::warning:: lines; a refusal is one line and exit 1.
#   - No v* tag: nothing, unless FIRST_VERSION (0.x.y) is given; the first release is the owner's act.
#   - The latest v* tag has no GitHub release: refused. nightly.yml creates every tag together with its
#     release, so that tag was pushed by hand (scripts/github-settings.sh, the "release tags" ruleset).
#   - Otherwise a version when a releasable commit follows the tag: `git cliff --bumped-version`.
#   - Refused: a tag nearer HEAD than the latest with no release; a version not above the latest tag;
#     a version of 1.0 or more; a tag of that version that exists already.
#   - ci.yml must have passed on a push of HEAD: else a schedule releases nothing, with a warning, and a
#     dispatch is refused.
#   - publish=true on a schedule with a version, or on a dispatch with PUBLISH=true; a dispatch without
#     it is the dry run: built and installed, not published.
# Needs git, git-cliff and gh (GH_TOKEN) on PATH.
set -euo pipefail
export LC_ALL=C
die() { echo "release-plan: $*" >&2; exit 1; }
usage() { sed -n 's/^#   //p' "$0" >&2; exit 2; }

event="${EVENT:-}" first="${FIRST_VERSION:-}" publish="${PUBLISH:-}" repo="${GH_REPO:-}"
case "$event" in schedule | workflow_dispatch) ;; *) usage ;; esac
case "$publish" in true | false | '') ;; *) usage ;; esac
[ -n "$repo" ] || usage

sha="$(git rev-parse HEAD)"
[[ "$sha" =~ ^[0-9a-f]{40}$ ]] || die "HEAD is '$sha', not a commit"

# result <version>: the three lines; a version is published on a schedule, or when the dispatch asks.
result() {
  local p=false
  if [ -n "$1" ] && { [ "$event" = schedule ] || [ "$publish" = true ]; }; then p=true; fi
  printf 'version=%s\nsha=%s\npublish=%s\n' "$1" "$sha" "$p"
}

# has_release <tag>: refuses a tag that has no GitHub release.
has_release() {
  local answer
  if ! answer="$(gh release view "$1" --json tagName --jq .tagName 2>&1)"; then
    if [[ "$answer" == *"release not found"* ]]; then
      die "the tag $1 has no GitHub release: it was not made by nightly.yml — disable the \"release tags\" ruleset, delete the tag, enable the ruleset"
    fi
    die "cannot look up the release of $1: $(printf '%s' "$answer" | tr '\n' ' ')"
  fi
  [ "$answer" = "$1" ] || die "gh release view $1 answered '$answer'"
}

# above <x.y.z> <x.y.z>: whether the first version is higher than the second.
above() {
  local a1 a2 a3 b1 b2 b3
  IFS=. read -r a1 a2 a3 <<< "$1"
  IFS=. read -r b1 b2 b3 <<< "$2"
  if [ "$a1" -ne "$b1" ]; then [ "$a1" -gt "$b1" ]; return; fi
  if [ "$a2" -ne "$b2" ]; then [ "$a2" -gt "$b2" ]; return; fi
  [ "$a3" -gt "$b3" ]
}

# The listing on its own, so a failure of git is a refusal and not "no tag".
tags="$(git tag --merged HEAD --list 'v[0-9]*' --sort=-v:refname 2>&1)" || die "cannot list the v* tags: $(printf '%s' "$tags" | tr '\n' ' ')"
last=""
while IFS= read -r tag; do
  if [[ "$tag" =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]]; then last="$tag"; break; fi
done <<< "$tags"

if [ -z "$last" ]; then
  if [ -z "$first" ]; then
    echo "::notice::no v* tag: the first release is dispatched with first_version" >&2
    result ""
    exit 0
  fi
  [[ "$first" =~ ^0\.[0-9]+\.[0-9]+$ ]] || die "first_version $first is not 0.x.y"
  next="$first"
else
  [ -z "$first" ] || die "first_version is for the first release only; $last exists"
  has_release "$last"
  # git-cliff bumps from the tag nearest HEAD, which a tag pushed by hand on a newer commit can be.
  nearest="$(git describe --tags --abbrev=0 --match 'v[0-9]*' 2> /dev/null || true)"
  if [[ "$nearest" =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]] && [ "$nearest" != "$last" ]; then has_release "$nearest"; fi
  # A breaking change of any type counts; otherwise only feat, fix, perf and revert.
  # Read whole, not piped into grep -q: grep would stop at the first match and a long log would
  # then fail on SIGPIPE under pipefail, which reads as no releasable commit.
  subjects="$(git log --format=%s "$last..HEAD")"
  if ! grep -E '^(feat|fix|perf|revert)(\([^)]*\))?!?: |^[a-z]+(\([^)]*\))?!: ' > /dev/null <<< "$subjects"; then
    echo "::notice::no releasable commit since $last" >&2
    result ""
    exit 0
  fi
  proposed="$(git cliff --bumped-version)"
  next="${proposed#v}"
  [[ "$next" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || die "git-cliff proposes '$proposed', which is no x.y.z"
  if [ "v$next" = "$last" ]; then
    echo "::notice::git-cliff proposes no version after $last" >&2
    result ""
    exit 0
  fi
  above "$next" "${last#v}" || die "git-cliff proposes $next, which is not above $last: a v* tag was pushed by hand"
  [ "${next%%.*}" = 0 ] || die "git-cliff proposes $next; droidless stays 0.x until every milestone is accepted"
fi

# gh release create on a tag that exists releases that tag, wherever it points, and ignores --target.
if git rev-parse -q --verify "refs/tags/v$next" > /dev/null; then
  die "the tag v$next exists already, on another commit than $sha; gh release create would release that tag"
fi

passed="$(gh api "repos/$repo/actions/workflows/ci.yml/runs?head_sha=$sha&event=push&status=success" --jq .total_count)"
[[ "$passed" =~ ^[0-9]+$ ]] || die "gh api answered '$passed' for ci.yml's passed runs on $sha"
if [ "$passed" = 0 ]; then
  [ "$event" = schedule ] || die "ci.yml has not passed on $sha"
  echo "::warning::not releasing v$next: ci.yml has not passed on $sha" >&2
  result ""
  exit 0
fi

if [ "$event" = schedule ] || [ "$publish" = true ]; then
  echo "::notice::releasing v$next from $sha" >&2
else
  echo "::notice::dry run: v$next from $sha is built and installed, not published (dispatch with publish: true to publish)" >&2
fi
result "$next"
