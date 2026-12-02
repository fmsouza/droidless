#!/usr/bin/env bash
# Installs a release from its assets before they are published, as a user would (M10 D9, D12):
#   scripts/verify-release.sh <version> <dist>
# <dist> holds what scripts/release-assets.sh made: the archives, SHA256SUMS and install.sh. They
# are laid out as a GitHub release serves them, <tmp>/rel/download/v<version>/ and
# <tmp>/rel/latest/download/, and <dist>/install.sh installs from there
# (DROIDLESS_RELEASE_BASE=file://<tmp>/rel) twice, into fresh prefixes: pinned to <version>
# (DROIDLESS_VERSION), then as the latest. Each time `droidless --version` must print
# "droidless <version>", share/droidless/VERSION must be <version>, the installed binary must pass
# `check-release-binary.sh strings`, and on macOS `codesign --verify --strict`. The archive is this
# machine's (DROIDLESS_UNAME_S and DROIDLESS_UNAME_M pass through to install.sh). On Windows:
# scripts/verify-release.ps1.
set -euo pipefail
die() { echo "verify-release: $*" >&2; exit 1; }
[ $# -eq 2 ] || { echo "usage: scripts/verify-release.sh <version> <dist>" >&2; exit 2; }
version="$1" dist="$2"
if [[ ! "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.]+)?$ ]]; then
  echo "verify-release: '$version' is not a version: x.y.z or x.y.z-<pre-release>" >&2
  exit 2
fi
for f in SHA256SUMS install.sh; do
  [ -f "$dist/$f" ] || die "no $dist/$f (run scripts/release-assets.sh first)"
done
dist="$(cd "$dist" && pwd)"
here="$(cd "$(dirname "$0")" && pwd)"
t="$(mktemp -d)"
trap 'rm -rf "$t"' EXIT
mkdir -p "$t/rel/download/v$version" "$t/rel/latest/download"
for f in "$dist"/*; do
  [ -f "$f" ] || continue
  cp "$f" "$t/rel/download/v$version/"
  cp "$f" "$t/rel/latest/download/"
done

# check <label> <prefix>
check() {
  local got
  got="$("$2/bin/droidless" --version)" || die "$1: $2/bin/droidless --version failed"
  [ "$got" = "droidless $version" ] || die "$1: droidless --version printed '$got', not 'droidless $version'"
  got="$(cat "$2/share/droidless/VERSION")" || die "$1: no share/droidless/VERSION"
  [ "$got" = "$version" ] || die "$1: share/droidless/VERSION is '$got', not '$version'"
  "$here/check-release-binary.sh" strings "$2/bin/droidless" || die "$1: the installed binary is not a release build"
  if [ "${DROIDLESS_UNAME_S:-$(uname -s)}" = Darwin ]; then
    codesign --verify --strict "$2/bin/droidless" || die "$1: the installed binary's signature does not verify"
  fi
  echo "verify-release: $1: droidless $version installed, and it reports $version"
}

DROIDLESS_RELEASE_BASE="file://$t/rel" DROIDLESS_VERSION="$version" DROIDLESS_PREFIX="$t/pinned" \
  sh "$dist/install.sh" || die "install.sh failed for v$version"
check "v$version" "$t/pinned"
env -u DROIDLESS_VERSION DROIDLESS_RELEASE_BASE="file://$t/rel" DROIDLESS_PREFIX="$t/latest" \
  sh "$dist/install.sh" || die "install.sh failed for the latest release"
check latest "$t/latest"
