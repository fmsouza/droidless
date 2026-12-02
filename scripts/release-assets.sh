#!/usr/bin/env bash
# The release's assets, beside the four tarballs and the zip the build legs made (M10 D8):
#   scripts/release-assets.sh <version> <dist> [<installers-dir>]
# <dist> must hold exactly droidless-<version>-<linux|macos>-<x86_64|arm64>.tar.gz and
# droidless-<version>-windows-x86_64.zip, each checked by `package-release.sh --check`. Copies
# install.sh and install.ps1 from <installers-dir> (default: this script's directory) into <dist>
# and writes <dist>/SHA256SUMS: sha256sum's format, sorted by name, the five archives and the two
# installers. The release workflow's verify and publish jobs both run it, on the archives whose sums
# the build jobs said (scripts/package-sums.sh), so what is installed before publishing is what is
# published.
set -euo pipefail
export LC_ALL=C
die() { echo "release-assets: $*" >&2; exit 1; }
version="${1:-}" dist="${2:-}"
if [ $# -lt 2 ] || [ $# -gt 3 ]; then
  echo "usage: release-assets.sh <version> <dist> [<installers-dir>]" >&2
  exit 2
fi
[ -d "$dist" ] || die "no directory $dist"
here="$(cd "$(dirname "$0")" && pwd)"
installers="${3:-$here}"
for f in install.sh install.ps1; do
  [ -f "$installers/$f" ] || die "no $f in $installers"
done

want=()
for os in linux macos; do
  for arch in arm64 x86_64; do want+=("droidless-$version-$os-$arch.tar.gz"); done
done
want+=("droidless-$version-windows-x86_64.zip")
got=()
# Whatever is there, a directory or a dotfile too; only what a first run of this script wrote may be.
while IFS= read -r f; do got+=("$f"); done < <(cd "$dist" && find . -mindepth 1 -maxdepth 1 \
  ! -name SHA256SUMS ! -name install.sh ! -name install.ps1 | sed 's#^\./##' | sort)
[ "${got[*]-}" = "${want[*]}" ] || die "$dist holds [${got[*]-}], expected [${want[*]}]"
for os in linux macos; do
  for arch in arm64 x86_64; do
    "$here/package-release.sh" --check "$os" "$arch" "$version" "$dist/droidless-$version-$os-$arch.tar.gz" \
      || die "the $os $arch archive is not as it must be"
  done
done
"$here/package-release.sh" --check windows x86_64 "$version" "$dist/droidless-$version-windows-x86_64.zip" \
  || die "the windows x86_64 archive is not as it must be"

cp "$installers/install.sh" "$installers/install.ps1" "$dist/"
all=("${want[@]}" install.ps1 install.sh)
sorted=()
while IFS= read -r f; do sorted+=("$f"); done < <(printf '%s\n' "${all[@]}" | sort)
if command -v sha256sum > /dev/null 2>&1; then
  (cd "$dist" && sha256sum "${sorted[@]}") > "$dist/SHA256SUMS"
else
  (cd "$dist" && shasum -a 256 "${sorted[@]}") > "$dist/SHA256SUMS"
fi
cat "$dist/SHA256SUMS"
