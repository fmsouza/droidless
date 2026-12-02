#!/usr/bin/env bash
# scripts/package-sums.sh: the sums of the five packages and the check against them (M10 D8).
#   bash scripts/tests/package-sums.test.sh
# shellcheck disable=SC2329 # the tests are called by name, through run_tests.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
# shellcheck source=scripts/tests/lib.sh
. "$here/lib.sh"
sums="$(cd "$here/.." && pwd)/package-sums.sh"
hash64() { printf '%064d' "$1"; }

# A directory holding the five packages of 1.2.3, each a different few bytes.
five() {
  local d n=0 f
  d="$(tmpdir)"
  for f in linux-arm64.tar.gz linux-x86_64.tar.gz macos-arm64.tar.gz macos-x86_64.tar.gz windows-x86_64.zip; do
    n=$((n + 1))
    printf 'package %s\n' "$n" > "$d/droidless-1.2.3-$f"
  done
  printf '%s\n' "$d"
}

sums_one_prints_the_name_and_the_sum_when_the_directory_holds_that_package() {
  # Arrange
  local d want
  d="$(tmpdir)"
  printf 'bytes\n' > "$d/droidless-1.2.3-macos-arm64.tar.gz"
  want="$(printf 'bytes\n' | shasum -a 256 | cut -c1-64)"
  # Act
  ok "$sums" one macos-arm64 "$d"
  # Assert
  [ "$(cat "$out")" = "macos-arm64=$want" ] || fail "it printed $(cat "$out")"
}

sums_one_refuses_when_the_extension_is_not_the_platforms() {
  # Arrange
  local d
  d="$(tmpdir)"
  printf 'bytes\n' > "$d/droidless-1.2.3-macos-arm64.zip"
  # Act
  exits 1 "$sums" one macos-arm64 "$d"
  # Assert
  case "$(cat "$err")" in *"package-sums: "*) ;; *) fail "it said: $(cat "$err")" ;; esac
}

sums_one_refuses_when_the_package_is_a_directory() {
  # Arrange
  local d
  d="$(tmpdir)"
  mkdir "$d/droidless-1.2.3-macos-arm64.tar.gz"
  # Act
  exits 1 "$sums" one macos-arm64 "$d"
  # Assert
  case "$(cat "$err")" in "package-sums: "*) ;; *) fail "it said: $(cat "$err")" ;; esac
}

sums_all_is_sorted_when_given_five_packages() {
  # Arrange, Act
  ok "$sums" all 1.2.3 \
    "windows-x86_64=$(hash64 5)" "macos-x86_64=$(hash64 4)" "linux-x86_64=$(hash64 2)" \
    "macos-arm64=$(hash64 3)" "linux-arm64=$(hash64 1)"
  # Assert
  [ "$(cat "$out")" = "$(printf '%s\n' \
    "$(hash64 1)  droidless-1.2.3-linux-arm64.tar.gz" \
    "$(hash64 2)  droidless-1.2.3-linux-x86_64.tar.gz" \
    "$(hash64 3)  droidless-1.2.3-macos-arm64.tar.gz" \
    "$(hash64 4)  droidless-1.2.3-macos-x86_64.tar.gz" \
    "$(hash64 5)  droidless-1.2.3-windows-x86_64.zip")" ] || fail "it printed: $(cat "$out")"
}

sums_all_refuses_when_a_package_is_repeated_or_malformed() {
  # Arrange, Act, Assert
  exits 1 "$sums" all 1.2.3 "linux-arm64=$(hash64 1)" "linux-arm64=$(hash64 1)" \
    "macos-arm64=$(hash64 3)" "macos-x86_64=$(hash64 4)" "windows-x86_64=$(hash64 5)"
  case "$(cat "$err")" in *"linux-arm64 is there twice"*) ;; *) fail "it said: $(cat "$err")" ;; esac
  exits 1 "$sums" all 1.2.3 "linux-arm64=nothing" "linux-x86_64=$(hash64 2)" \
    "macos-arm64=$(hash64 3)" "macos-x86_64=$(hash64 4)" "windows-x86_64=$(hash64 5)"
  case "$(cat "$err")" in *"did not say its sum"*) ;; *) fail "it said: $(cat "$err")" ;; esac
}

check_accepts_the_directory_when_every_package_is_the_one_built() {
  # Arrange
  local d
  d="$(five)"
  "$sums" all 1.2.3 \
    "linux-arm64=$(cd "$d" && shasum -a 256 droidless-1.2.3-linux-arm64.tar.gz | cut -c1-64)" "linux-x86_64=$(cd "$d" && shasum -a 256 droidless-1.2.3-linux-x86_64.tar.gz | cut -c1-64)" \
    "macos-arm64=$(cd "$d" && shasum -a 256 droidless-1.2.3-macos-arm64.tar.gz | cut -c1-64)" \
    "macos-x86_64=$(cd "$d" && shasum -a 256 droidless-1.2.3-macos-x86_64.tar.gz | cut -c1-64)" \
    "windows-x86_64=$(cd "$d" && shasum -a 256 droidless-1.2.3-windows-x86_64.zip | cut -c1-64)" > "$d.sums"
  # Act, Assert
  ok "$sums" check "$d.sums" "$d"
}

check_refuses_when_a_package_is_not_the_one_built() {
  # Arrange
  local d got want
  d="$(five)"
  want="$(cd "$d" && shasum -a 256 droidless-1.2.3-linux-arm64.tar.gz | cut -c1-64)"
  { printf '%s  droidless-1.2.3-linux-arm64.tar.gz\n' "$want"
    (cd "$d" && shasum -a 256 droidless-1.2.3-linux-x86_64.tar.gz droidless-1.2.3-macos-arm64.tar.gz \
      droidless-1.2.3-macos-x86_64.tar.gz droidless-1.2.3-windows-x86_64.zip | sed 's/ \*/  /')
  } > "$d.sums"
  printf 'package 9\n' > "$d/droidless-1.2.3-linux-arm64.tar.gz"
  got="$(cd "$d" && shasum -a 256 droidless-1.2.3-linux-arm64.tar.gz | cut -c1-64)"
  # Act
  exits 1 "$sums" check "$d.sums" "$d"
  # Assert
  [ "$(cat "$err")" = "package-sums: droidless-1.2.3-linux-arm64.tar.gz is not the one that was built ($got, not $want)" ] \
    || fail "it said: $(cat "$err")"
}

check_refuses_when_a_package_is_absent_or_not_listed() {
  # Arrange
  local d
  d="$(five)"
  (cd "$d" && shasum -a 256 droidless-*.tar.gz droidless-*.zip) > "$d.sums"
  rm "$d/droidless-1.2.3-macos-x86_64.tar.gz"
  # Act, Assert
  exits 1 "$sums" check "$d.sums" "$d"
  case "$(cat "$err")" in *"not the archives that were built"*) ;; *) fail "it said: $(cat "$err")" ;; esac
  printf 'x\n' > "$d/droidless-1.2.3-macos-x86_64.tar.gz"
  printf 'x\n' > "$d/droidless-1.2.3-linux-riscv64.tar.gz"
  exits 1 "$sums" check "$d.sums" "$d"
  case "$(cat "$err")" in *"not the archives that were built"*) ;; *) fail "it said: $(cat "$err")" ;; esac
}

run_tests \
  sums_one_prints_the_name_and_the_sum_when_the_directory_holds_that_package \
  sums_one_refuses_when_the_extension_is_not_the_platforms \
  sums_one_refuses_when_the_package_is_a_directory \
  sums_all_is_sorted_when_given_five_packages \
  sums_all_refuses_when_a_package_is_repeated_or_malformed \
  check_accepts_the_directory_when_every_package_is_the_one_built \
  check_refuses_when_a_package_is_not_the_one_built \
  check_refuses_when_a_package_is_absent_or_not_listed
