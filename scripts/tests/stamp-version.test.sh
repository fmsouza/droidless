#!/usr/bin/env bash
# scripts/stamp-version.sh on a copy of fixtures/stamp, a two-crate workspace with no external
# dependency, so cargo needs neither a registry nor the network.
#   bash scripts/tests/stamp-version.test.sh
# shellcheck disable=SC2329 # the tests are called by name, through run_tests.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
# shellcheck source=scripts/tests/lib.sh
. "$here/lib.sh"
stamp="$(cd "$here/.." && pwd)/stamp-version.sh"
# The em dash, built at run time so this file stays ASCII.
dash="$(printf '\342\200\224')"

# A fresh copy of the fixture workspace; prints its path.
workspace() {
  local w
  w="$(tmpdir)"
  cp -R "$here/fixtures/stamp/." "$w/"
  printf '%s\n' "$w"
}

# Every member of the workspace at <dir>, as `<name> <version>` lines, sorted, from cargo metadata.
members() {
  local python
  python="$(command -v python3 || command -v python)"
  (cd "$1" && cargo metadata --no-deps --offline --format-version 1) | "$python" -I -c '
import json, sys
m = json.load(sys.stdin)
ids = set(m["workspace_members"])
for p in sorted(m["packages"], key=lambda p: p["name"]):
    if p["id"] in ids:
        print(p["name"], p["version"])
'
}

# The version Cargo.lock records for a package.
locked() {
  awk -v n="name = \"$2\"" '$0 == n { getline; print; exit }' "$1/Cargo.lock"
}

stamp_rewrites_the_workspace_and_its_dependencies_when_given_a_version() {
  # Arrange
  local w
  w="$(workspace)"
  # Act
  ok bash "$stamp" --root "$w" 0.4.1
  # Assert
  [ "$(cat "$out")" = "stamped 0.4.1" ] || fail "it printed: $(cat "$out")"
  [ ! -s "$err" ] || fail "it wrote to stderr: $(cat "$err")"
  grep -qx 'version = "0.4.1"' "$w/Cargo.toml" || fail "[workspace.package] is not at 0.4.1"
  grep -qxF 'fixture-core = { version = "0.4.1", path = "crates/fixture-core" }' "$w/Cargo.toml" \
    || fail "[workspace.dependencies] does not say 0.4.1"
  ! grep -q '0\.0\.0' "$w/Cargo.toml" || fail "Cargo.toml still says 0.0.0: $(grep '0\.0\.0' "$w/Cargo.toml")"
  [ "$(members "$w")" = "$(printf 'fixture-app 0.4.1\nfixture-core 0.4.1')" ] \
    || fail "cargo metadata lists: $(members "$w" | tr '\n' ' ')"
  [ "$(locked "$w" fixture-app)" = 'version = "0.4.1"' ] || fail "Cargo.lock has fixture-app at $(locked "$w" fixture-app)"
  [ "$(locked "$w" fixture-core)" = 'version = "0.4.1"' ] || fail "Cargo.lock has fixture-core at $(locked "$w" fixture-core)"
}

stamp_accepts_a_pre_release_when_ci_packages() {
  # Arrange
  local w
  w="$(workspace)"
  # Act
  ok bash "$stamp" --root "$w" 0.0.0-dev
  # Assert
  [ "$(cat "$out")" = "stamped 0.0.0-dev" ] || fail "it printed: $(cat "$out")"
  grep -qx 'version = "0.0.0-dev"' "$w/Cargo.toml" || fail "[workspace.package] is not at 0.0.0-dev"
  [ "$(members "$w")" = "$(printf 'fixture-app 0.0.0-dev\nfixture-core 0.0.0-dev')" ] \
    || fail "cargo metadata lists: $(members "$w" | tr '\n' ' ')"
}

stamp_is_exit_2_when_the_version_is_not_semver() {
  # Arrange
  local w v
  w="$(workspace)"
  for v in 1.2 v1.2.3 ""; do
    # Act
    exits 2 bash "$stamp" --root "$w" "$v"
    # Assert
    [ ! -s "$out" ] || fail "'$v': it printed: $(cat "$out")"
    grep -q '^stamp-version: ' "$err" || fail "'$v': it said: $(cat "$err")"
    cmp -s "$w/Cargo.toml" "$here/fixtures/stamp/Cargo.toml" || fail "'$v': Cargo.toml changed"
    cmp -s "$w/Cargo.lock" "$here/fixtures/stamp/Cargo.lock" || fail "'$v': Cargo.lock changed"
  done
}

stamp_refuses_when_the_checkout_is_already_stamped() {
  # Arrange
  local w
  w="$(workspace)"
  ok bash "$stamp" --root "$w" 0.4.1
  cp "$w/Cargo.toml" "$w/stamped.toml"
  # Act
  exits 1 bash "$stamp" --root "$w" 0.4.2
  # Assert
  [ "$(cat "$err")" = "stamp-version: Cargo.toml is at 0.4.1, not 0.0.0 $dash stamp a clean checkout" ] \
    || fail "it said: $(cat "$err")"
  cmp -s "$w/Cargo.toml" "$w/stamped.toml" || fail "Cargo.toml changed"
}

stamp_keeps_the_comment_when_the_version_line_has_one() {
  # Arrange
  local w
  w="$(workspace)"
  sed 's/^version = "0\.0\.0"$/version = "0.0.0" # stamped by CI/' "$w/Cargo.toml" > "$w/edited.toml"
  cat "$w/edited.toml" > "$w/Cargo.toml"
  # Act
  ok bash "$stamp" --root "$w" 0.4.1
  # Assert
  grep -qx 'version = "0.4.1" # stamped by CI' "$w/Cargo.toml" || fail "the version line is: $(grep '^version' "$w/Cargo.toml")"
  [ "$(members "$w")" = "$(printf 'fixture-app 0.4.1\nfixture-core 0.4.1')" ] \
    || fail "cargo metadata lists: $(members "$w" | tr '\n' ' ')"
}

stamp_leaves_both_files_as_they_were_when_cargo_update_fails() {
  # Arrange: a cargo that spoils Cargo.lock and fails its update, and runs anything else.
  local w stub real
  w="$(workspace)"
  stub="$(tmpdir)"
  real="$(command -v cargo)"
  # shellcheck disable=SC2016 # the stub expands its own arguments.
  printf '#!/bin/sh\nif [ "$1" = update ]; then echo spoilt >> Cargo.lock; echo "error: no registry" >&2; exit 101; fi\nexec "%s" "$@"\n' \
    "$real" > "$stub/cargo"
  chmod +x "$stub/cargo"
  # Act
  exits 1 env PATH="$stub:$PATH" bash "$stamp" --root "$w" 0.4.1
  # Assert
  [ "$(tail -n 1 "$err")" = "stamp-version: cargo update failed; the registry must be fetched first (cargo fetch --locked)" ] \
    || fail "it said: $(cat "$err")"
  cmp -s "$w/Cargo.toml" "$here/fixtures/stamp/Cargo.toml" || fail "Cargo.toml changed: $(grep version "$w/Cargo.toml")"
  cmp -s "$w/Cargo.lock" "$here/fixtures/stamp/Cargo.lock" || fail "Cargo.lock changed"
  [ ! -s "$out" ] || fail "it printed: $(cat "$out")"
}

stamp_leaves_both_files_as_they_were_when_a_member_keeps_its_own_version() {
  # Arrange: fixture-app says 0.0.0 itself, so stamping the workspace cannot move it.
  local w
  w="$(workspace)"
  sed 's/^version\.workspace = true$/version = "0.0.0"/' "$w/crates/fixture-app/Cargo.toml" > "$w/app.toml"
  cat "$w/app.toml" > "$w/crates/fixture-app/Cargo.toml"
  cp "$w/Cargo.toml" "$w/before.toml"
  cp "$w/Cargo.lock" "$w/before.lock"
  # Act
  exits 1 bash "$stamp" --root "$w" 0.4.1
  # Assert
  [ "$(cat "$err")" = "stamp-version: not at 0.4.1 after stamping: fixture-app 0.0.0" ] || fail "it said: $(cat "$err")"
  cmp -s "$w/Cargo.toml" "$w/before.toml" || fail "Cargo.toml changed: $(grep version "$w/Cargo.toml")"
  cmp -s "$w/Cargo.lock" "$w/before.lock" || fail "Cargo.lock changed: $(grep version "$w/Cargo.lock")"
}

run_tests \
  stamp_rewrites_the_workspace_and_its_dependencies_when_given_a_version \
  stamp_accepts_a_pre_release_when_ci_packages \
  stamp_is_exit_2_when_the_version_is_not_semver \
  stamp_refuses_when_the_checkout_is_already_stamped \
  stamp_keeps_the_comment_when_the_version_line_has_one \
  stamp_leaves_both_files_as_they_were_when_cargo_update_fails \
  stamp_leaves_both_files_as_they_were_when_a_member_keeps_its_own_version
