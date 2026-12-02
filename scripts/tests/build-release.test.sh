#!/usr/bin/env bash
# scripts/build-release.sh with a stub cargo and rustup on PATH, so nothing is fetched or built:
# what it refuses before it builds (M10 D6(a)).
#   bash scripts/tests/build-release.test.sh
# shellcheck disable=SC2329 # the tests are called by name, through run_tests.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
# shellcheck source=scripts/tests/lib.sh
. "$here/lib.sh"
build="$(cd "$here/.." && pwd)/build-release.sh"

# The version the checkout's [workspace.package] says, so the build does not stamp it.
checkout_version() {
  awk '/^\[/ { s = $0; next } s == "[workspace.package]" && /^version/ { sub(/^[^"]*"/, ""); sub(/".*$/, ""); print; exit }' \
    "$here/../../Cargo.toml"
}

# A directory holding a cargo that logs its arguments to <dir>/calls and prints <tree> for
# `cargo tree`, and a rustup that does nothing; prints the directory.
stubs() {
  local d
  d="$(tmpdir)"
  printf '%s\n' "$1" > "$d/tree"
  # shellcheck disable=SC2016 # the stub expands its own arguments.
  printf '#!/bin/sh\necho "$*" >> "%s/calls"\nif [ "$1" = tree ]; then cat "%s/tree"; fi\n' "$d" "$d" > "$d/cargo"
  printf '#!/bin/sh\nexit 0\n' > "$d/rustup"
  chmod +x "$d/cargo" "$d/rustup"
  printf '%s\n' "$d"
}

build_refuses_before_building_when_the_tree_turns_the_test_endpoint_on() {
  # Arrange
  local stub
  stub="$(stubs 'droidless-http v0.0.0
|-- droidless-http feature "default"
`-- droidless-http feature "test-endpoint"
    `-- droidless-cli v0.0.0')"
  # Act
  exits 1 env PATH="$stub:$PATH" bash "$build" "$(checkout_version)" x86_64-unknown-linux-musl "$(tmpdir)/dist"
  # Assert
  [ "$(cat "$err")" = "build-release: droidless-cli would build droidless-http with test-endpoint" ] \
    || fail "it said: $(cat "$err")"
  grep -q '^tree -p droidless-cli -e normal,build,features -i droidless-http --target x86_64-unknown-linux-musl --locked$' "$stub/calls" \
    || fail "cargo was called: $(tr '\n' ';' < "$stub/calls")"
  ! grep -q '^build' "$stub/calls" || fail "it built: $(grep '^build' "$stub/calls")"
}

build_is_exit_2_when_the_target_is_not_a_release_target() {
  # Arrange
  local stub
  stub="$(stubs '')"
  # Act
  exits 2 env PATH="$stub:$PATH" bash "$build" "$(checkout_version)" riscv64gc-unknown-linux-gnu "$(tmpdir)/dist"
  # Assert
  [ "$(cat "$err")" = "build-release: 'riscv64gc-unknown-linux-gnu' is not a release target" ] \
    || fail "it said: $(cat "$err")"
  [ ! -e "$stub/calls" ] || fail "cargo was called: $(cat "$stub/calls")"
}

run_tests \
  build_refuses_before_building_when_the_tree_turns_the_test_endpoint_on \
  build_is_exit_2_when_the_target_is_not_a_release_target
