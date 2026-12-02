#!/usr/bin/env bash
# Builds, checks and packages one release binary of droidless (M10 D2, D4, D5, D6).
#   scripts/build-release.sh <version> <target> <out-dir>
# Targets: x86_64-unknown-linux-musl, aarch64-unknown-linux-musl (on a Linux runner of that
# architecture, with musl-tools), x86_64-apple-darwin, aarch64-apple-darwin (on macOS) and
# x86_64-pc-windows-msvc (on Windows). The checkout is stamped with <version> unless Cargo.toml
# already says it; `git checkout Cargo.toml Cargo.lock` undoes that.
set -euo pipefail
die() { echo "build-release: $*" >&2; exit 1; }
usage() { echo "usage: scripts/build-release.sh <version> <target> <out-dir>" >&2; exit 2; }

[ $# -eq 3 ] || usage
version="$1" target="$2"
if [[ ! "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.]+)?$ ]]; then
  echo "build-release: '$version' is not a version: x.y.z or x.y.z-<pre-release>" >&2
  exit 2
fi
# The archive is droidless-<version>-<os>-<arch> (D8).
exe=""
case "$target" in
  x86_64-unknown-linux-musl) os=linux arch=x86_64 ;;
  aarch64-unknown-linux-musl) os=linux arch=arm64 ;;
  x86_64-apple-darwin) os=macos arch=x86_64 ;;
  aarch64-apple-darwin) os=macos arch=arm64 ;;
  x86_64-pc-windows-msvc) os=windows arch=x86_64 exe=.exe ;;
  *)
    echo "build-release: '$target' is not a release target" >&2
    exit 2
    ;;
esac
# <out-dir> will hold the archive alone; absolute, as the steps below run at the root.
mkdir -p "$3"
out="$(cd "$3" && pwd)"
root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"

# Every platform's crates (no --target), so the offline steps after this one find them (pre-flight 2).
cargo fetch --locked
current="$(awk '
  /^\[/ { section = $0; next }
  section == "[workspace.package]" && /^version[ \t]*=/ {
    sub(/^version[ \t]*=[ \t]*"/, ""); sub(/".*$/, ""); print; exit
  }' Cargo.toml)"
if [ "$current" != "$version" ]; then
  scripts/stamp-version.sh "$version"
fi
rustup target add "$target"

# D6(a): the edges a release build resolves (normal and build, not dev) must not turn the test
# endpoint on (pre-flight 17).
tree="$(cargo tree -p droidless-cli -e normal,build,features -i droidless-http --target "$target" --locked)" \
  || die "cargo tree failed for $target"
if grep -q 'test-endpoint' <<< "$tree"; then
  die "droidless-cli would build droidless-http with test-endpoint"
fi

# D4: an environment RUSTFLAGS overrides [target] rustflags, so it says everything.
rustflags="-D warnings"
case "$os" in
  linux)
    rustflags="$rustflags -C target-feature=+crt-static"
    # ring compiles C for the target.
    export "CC_${target//-/_}=musl-gcc"
    ;;
  windows) rustflags="$rustflags -C target-feature=+crt-static" ;;
esac
RUSTFLAGS="$rustflags" cargo build --release --locked -p droidless-cli --target "$target"
binary="target/$target/release/droidless$exe"
[ -f "$binary" ] || die "cargo built no $binary"

# D5: no signing identity; an ad hoc signature, which Apple silicon requires.
if [ "$os" = macos ]; then
  codesign --force --sign - --identifier droidless --options runtime "$binary"
fi
scripts/check-release-binary.sh "$os" "$arch" "$binary"

licences="target/release-work/$target/licenses"
# The notices of an earlier build here would ship with this one.
rm -rf "$licences"
python3 -I scripts/third-party-licenses.py --target "$target" "$licences"
# D8: the archive, checked, and its path printed.
scripts/package-release.sh "$os" "$arch" "$version" "$binary" "$licences" "$out"
