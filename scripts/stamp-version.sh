#!/usr/bin/env bash
# Stamps a release version into a clean checkout's workspace (M10 D2): the `version` of
# [workspace.package] and every `version = "0.0.0", path = "crates/...` of
# [workspace.dependencies], then Cargo.lock. The tree in git stays at 0.0.0; only the build is
# stamped. cargo updates offline, so the registry must be fetched first (`cargo fetch --locked`,
# which build-release.sh runs).
#   scripts/stamp-version.sh [--root <dir>] <version>     (--root: the workspace; default this repository)
set -euo pipefail
die() { echo "stamp-version: $*" >&2; exit 1; }
usage() { echo "usage: scripts/stamp-version.sh [--root <dir>] <version>" >&2; exit 2; }
# The em dash, built at run time so this file stays ASCII.
dash="$(printf '\342\200\224')"

root="$(cd "$(dirname "$0")/.." && pwd)"
if [ "${1:-}" = --root ]; then
  [ $# -ge 2 ] || usage
  root="$2"
  shift 2
fi
[ $# -eq 1 ] || usage
v="$1"
if [[ ! "$v" =~ ^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.]+)?$ ]]; then
  echo "stamp-version: '$v' is not a version: x.y.z or x.y.z-<pre-release>" >&2
  exit 2
fi
manifest="$root/Cargo.toml"
[ -f "$manifest" ] || die "no Cargo.toml in $root"

current="$(awk '
  /^\[/ { section = $0; next }
  section == "[workspace.package]" && /^version[ \t]*=/ {
    sub(/^version[ \t]*=[ \t]*"/, ""); sub(/".*$/, ""); print; exit
  }' "$manifest")"
[ -n "$current" ] || die "Cargo.toml has no version in [workspace.package]"
[ "$current" = 0.0.0 ] || die "Cargo.toml is at $current, not 0.0.0 $dash stamp a clean checkout"

python="$(command -v python3 || command -v python)" || die "needs python3"
lock="$root/Cargo.lock"

# Any failure from here on puts Cargo.toml and Cargo.lock back as they were, byte for byte, so the
# checkout stays clean for another try. They are rewritten in place, so each keeps its mode.
tmp="$(mktemp -d)"
cp "$manifest" "$tmp/Cargo.toml.before"
had_lock=0
if [ -f "$lock" ]; then
  cp "$lock" "$tmp/Cargo.lock.before"
  had_lock=1
fi
finished=0
restore() {
  if [ "$finished" = 0 ]; then
    cat "$tmp/Cargo.toml.before" > "$manifest"
    if [ "$had_lock" = 1 ]; then cat "$tmp/Cargo.lock.before" > "$lock"; else rm -f "$lock"; fi
  fi
  rm -rf "$tmp"
}
trap restore EXIT
trap 'exit 1' HUP INT TERM

# The version line may end in a comment, which is kept.
awk -v v="$v" '
  /^\[/ { section = $0 }
  section == "[workspace.package]" && /^version[ \t]*=[ \t]*"0\.0\.0"[ \t]*(#.*)?$/ {
    sub(/"0\.0\.0"/, "\"" v "\""); stamped = 1
  }
  section == "[workspace.dependencies]" {
    sub(/version = "0\.0\.0", path = "crates\//, "version = \"" v "\", path = \"crates/")
  }
  { print }
  END { exit !stamped }' "$manifest" > "$tmp/Cargo.toml" \
  || die "cannot rewrite the version line of [workspace.package]: it must read version = \"0.0.0\""
cat "$tmp/Cargo.toml" > "$manifest"

(cd "$root" && cargo update --workspace --offline --quiet) \
  || die "cargo update failed; the registry must be fetched first (cargo fetch --locked)"

# Every workspace member is at the version: one that does not inherit it would ship as 0.0.0.
meta="$(cd "$root" && cargo metadata --no-deps --offline --format-version 1)" || die "cargo metadata failed"
odd="$("$python" -I -c '
import json, sys
v = sys.argv[1]
m = json.load(sys.stdin)
ids = set(m["workspace_members"])
packages = [p for p in m["packages"] if p["id"] in ids]
print(", ".join(p["name"] + " " + p["version"] for p in packages if p["version"] != v) if packages else "no member")
' "$v" <<< "$meta")" || die "cannot read cargo metadata"
[ -z "$odd" ] || die "not at $v after stamping: $odd"
finished=1
echo "stamped $v"
