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

check_fails_on_linux_when_readelf_is_missing() {
  # Arrange: a PATH that holds grep and nothing else.
  local f bin
  f="$(binary DROIDLESS_NO_SECRET_STORE)"
  bin="$(tmpdir)"
  ln -s "$(command -v grep)" "$bin/grep"
  # Act
  exits 1 env PATH="$bin" "$BASH" "$check" linux x86_64 "$f"
  # Assert
  [ "$(cat "$err")" = "check-release-binary: readelf is not installed" ] || fail "it said: $(cat "$err")"
}

# The architecture this machine runs, and the other one, in the release's names.
host_arch() {
  case "$(uname -m)" in
    x86_64) echo x86_64 ;;
    aarch64 | arm64) echo arm64 ;;
    *) fail "no release for $(uname -m)" ;;
  esac
}
other_arch() {
  if [ "$(host_arch)" = x86_64 ]; then echo arm64; else echo x86_64; fi
}

# A program compiled here that holds the control string; prints its path. Extra arguments go to cc.
compiled() {
  local d
  d="$(tmpdir)"
  printf '#include <stdio.h>\nint main(void) { puts("DROIDLESS_NO_SECRET_STORE"); return 0; }\n' > "$d/main.c"
  cc -o "$d/droidless" "$@" "$d/main.c" 2> "$d/cc.err" || fail "cc failed: $(cat "$d/cc.err")"
  printf '%s\n' "$d/droidless"
}

check_fails_on_linux_when_the_binary_is_dynamic() {
  # Arrange
  local f
  f="$(tmpdir)/droidless"
  cp /bin/ls "$f"
  printf 'DROIDLESS_NO_SECRET_STORE\000' >> "$f"
  # Act
  exits 1 bash "$check" linux "$(host_arch)" "$f"
  # Assert
  [ "$(cat "$err")" = "check-release-binary: $f is not static: it asks for an interpreter" ] \
    || fail "it said: $(cat "$err")"
}

check_passes_on_linux_when_the_binary_is_static() {
  # Arrange
  local f
  f="$(compiled -static)"
  # Act
  ok bash "$check" linux "$(host_arch)" "$f"
  # Assert
  [ ! -s "$err" ] || fail "it wrote to stderr: $(cat "$err")"
}

check_fails_on_linux_when_the_binary_needs_a_library() {
  # Arrange: a shared object asks for no interpreter, but needs the C library.
  local f
  f="$(compiled -shared -fPIC)"
  # Act
  exits 1 bash "$check" linux "$(host_arch)" "$f"
  # Assert
  grep -qx "check-release-binary: $f needs libc\.so.*" "$err" || fail "it said: $(cat "$err")"
}

check_fails_on_linux_when_the_binary_is_for_another_architecture() {
  # Arrange
  local f other
  f="$(compiled -static)"
  other="$(other_arch)"
  # Act
  exits 1 bash "$check" linux "$other" "$f"
  # Assert
  [ "$(cat "$err")" = "check-release-binary: $f is not $other" ] || fail "it said: $(cat "$err")"
}

check_passes_on_macos_when_the_binary_is_signed_and_of_one_architecture() {
  # Arrange
  local f arch
  arch="$(host_arch)"
  f="$(compiled -arch "$arch")"
  codesign --force --sign - "$f" 2> /dev/null
  # Act
  ok bash "$check" macos "$arch" "$f"
  # Assert
  [ ! -s "$err" ] || fail "it wrote to stderr: $(cat "$err")"
}

check_fails_on_macos_when_the_binary_is_unsigned() {
  # Arrange
  local f arch
  arch="$(host_arch)"
  f="$(compiled -arch "$arch")"
  codesign --remove-signature "$f"
  # Act
  exits 1 bash "$check" macos "$arch" "$f"
  # Assert
  [ "$(cat "$err")" = "check-release-binary: the signature of $f does not verify" ] || fail "it said: $(cat "$err")"
}

check_fails_on_macos_when_the_binary_is_for_another_architecture() {
  # Arrange
  local f other
  f="$(compiled -arch "$(host_arch)")"
  codesign --force --sign - "$f" 2> /dev/null
  other="$(other_arch)"
  # Act
  exits 1 bash "$check" macos "$other" "$f"
  # Assert
  [ "$(cat "$err")" = "check-release-binary: $f is not $other" ] || fail "it said: $(cat "$err")"
}

tests=(
  check_passes_when_the_bytes_hold_the_control_and_not_the_endpoint
  check_fails_when_the_bytes_hold_the_test_endpoint
  check_fails_when_the_bytes_hold_neither_string
  check_fails_on_windows_when_the_bytes_name_vcruntime
  check_is_exit_2_when_the_system_is_unknown
  check_fails_on_linux_when_readelf_is_missing
)
# readelf, a dynamic ELF program to copy and a C compiler that links statically are on Linux;
# codesign, lipo and Xcode's compiler on macOS.
case "$(uname -s)" in
  Linux)
    tests+=(
      check_fails_on_linux_when_the_binary_is_dynamic
      check_passes_on_linux_when_the_binary_is_static
      check_fails_on_linux_when_the_binary_needs_a_library
      check_fails_on_linux_when_the_binary_is_for_another_architecture
    )
    ;;
  Darwin)
    tests+=(
      check_passes_on_macos_when_the_binary_is_signed_and_of_one_architecture
      check_fails_on_macos_when_the_binary_is_unsigned
      check_fails_on_macos_when_the_binary_is_for_another_architecture
    )
    ;;
esac
run_tests "${tests[@]}"
