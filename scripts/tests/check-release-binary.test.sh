#!/usr/bin/env bash
# scripts/check-release-binary.sh on files made here: the byte search that proves a release has no
# test endpoint (M10 D6(c)), and the per-system checks that a stand-in can fail.
#   bash scripts/tests/check-release-binary.test.sh
# shellcheck disable=SC2329 # the tests are called by name, through run_tests.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
# shellcheck source=scripts/tests/lib.sh
. "$here/lib.sh"
check="$(cd "$here/.." && pwd)/check-release-binary.sh"

# A file of binary bytes holding each given string between NULs; prints its path.
binary() {
  local f s
  f="$(tmpdir)/droidless"
  {
    printf '\177ELF\002\001\001\000\000\000'
    for s in "$@"; do printf '\000%s\000' "$s"; done
    printf '\377\376end\000'
  } > "$f"
  printf '%s\n' "$f"
}

check_passes_when_the_bytes_hold_the_control_and_not_the_endpoint() {
  # Arrange
  local f
  f="$(binary DROIDLESS_NO_SECRET_STORE)"
  # Act
  ok bash "$check" strings "$f"
  # Assert
  [ ! -s "$err" ] || fail "it wrote to stderr: $(cat "$err")"
}

check_fails_when_the_bytes_hold_the_test_endpoint() {
  # Arrange
  local f
  f="$(binary DROIDLESS_NO_SECRET_STORE DROIDLESS_TEST_ENDPOINT)"
  # Act
  exits 1 bash "$check" strings "$f"
  # Assert
  [ "$(cat "$err")" = "check-release-binary: $f holds DROIDLESS_TEST_ENDPOINT: it was built with the test-endpoint feature" ] \
    || fail "it said: $(cat "$err")"
}

check_fails_when_the_bytes_hold_neither_string() {
  # Arrange
  local f
  f="$(binary DROIDLESS_NO_SECRET DROIDLESS_TEST)"
  # Act
  exits 1 bash "$check" strings "$f"
  # Assert
  [ "$(cat "$err")" = "check-release-binary: $f does not hold DROIDLESS_NO_SECRET_STORE, so the search proves nothing" ] \
    || fail "it said: $(cat "$err")"
}

check_fails_on_linux_when_the_binary_is_dynamic() {
  # Arrange
  local f arch
  f="$(tmpdir)/droidless"
  cp /bin/ls "$f"
  printf 'DROIDLESS_NO_SECRET_STORE\000' >> "$f"
  case "$(uname -m)" in
    x86_64) arch=x86_64 ;;
    aarch64) arch=arm64 ;;
    *) fail "no release for $(uname -m)" ;;
  esac
  # Act
  exits 1 bash "$check" linux "$arch" "$f"
  # Assert
  [ "$(cat "$err")" = "check-release-binary: $f is not static: it asks for an interpreter" ] \
    || fail "it said: $(cat "$err")"
}

check_fails_on_windows_when_the_bytes_name_vcruntime() {
  # Arrange
  local vcruntime ucrt
  vcruntime="$(binary DROIDLESS_NO_SECRET_STORE VCRUNTIME140.dll)"
  ucrt="$(binary DROIDLESS_NO_SECRET_STORE API-MS-WIN-CRT-RUNTIME-L1-1-0.DLL)"
  # Act, Assert
  exits 1 bash "$check" windows x86_64 "$vcruntime"
  [ "$(cat "$err")" = "check-release-binary: $vcruntime imports VCRUNTIME140.dll or a UCRT library: build with +crt-static" ] \
    || fail "VCRUNTIME140.dll: it said: $(cat "$err")"
  exits 1 bash "$check" windows x86_64 "$ucrt"
  [ "$(cat "$err")" = "check-release-binary: $ucrt imports VCRUNTIME140.dll or a UCRT library: build with +crt-static" ] \
    || fail "the UCRT: it said: $(cat "$err")"
}

check_is_exit_2_when_the_system_is_unknown() {
  # Arrange
  local f
  f="$(binary DROIDLESS_NO_SECRET_STORE)"
  # Act
  exits 2 bash "$check" solaris x86_64 "$f"
  # Assert
  grep -q '^usage: ' "$err" || fail "it said: $(cat "$err")"
}

tests=(
  check_passes_when_the_bytes_hold_the_control_and_not_the_endpoint
  check_fails_when_the_bytes_hold_the_test_endpoint
  check_fails_when_the_bytes_hold_neither_string
  check_fails_on_windows_when_the_bytes_name_vcruntime
  check_is_exit_2_when_the_system_is_unknown
)
# readelf, and a dynamic ELF program to copy, are on Linux only.
if [ "$(uname -s)" = Linux ]; then
  tests+=(check_fails_on_linux_when_the_binary_is_dynamic)
fi
run_tests "${tests[@]}"
