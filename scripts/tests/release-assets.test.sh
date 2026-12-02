#!/usr/bin/env bash
# scripts/release-assets.sh: the release's seven sums and its two installers (M10 D8, pre-flight 4).
#   bash scripts/tests/release-assets.test.sh
# shellcheck disable=SC2329 # the tests are called by name, through run_tests.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
# shellcheck source=scripts/tests/lib.sh
. "$here/lib.sh"
# shellcheck source=scripts/tests/packaging.sh
. "$here/packaging.sh"
assets="$scripts_dir/release-assets.sh"
installers="$here/fixtures/installers"

# A dist holding the five real archives of 1.2.3.
dist() {
  local d pair
  d="$(tmpdir)"
  for pair in linux:x86_64 linux:arm64 macos:x86_64 macos:arm64 windows:x86_64; do
    package "${pair%%:*}" "${pair##*:}" 1.2.3 "$d" > /dev/null
  done
  printf '%s\n' "$d"
}

assets_write_seven_sums_and_both_installers_when_dist_is_complete() {
  # Arrange
  local d
  d="$(dist)"
  # Act
  ok "$assets" 1.2.3 "$d" "$installers"
  # Assert
  [ "$(wc -l < "$d/SHA256SUMS" | tr -d ' ')" = 7 ] || fail "SHA256SUMS: $(cat "$d/SHA256SUMS")"
  [ "$(cut -c67- "$d/SHA256SUMS")" = "$(cut -c67- "$d/SHA256SUMS" | LC_ALL=C sort)" ] || fail "not sorted"
  if [ ! -f "$d/install.sh" ] || [ ! -f "$d/install.ps1" ]; then fail "the installers were not copied"; fi
  cmp "$installers/install.sh" "$d/install.sh" || fail "install.sh differs"
  (cd "$d" && shasum -a 256 -c SHA256SUMS > /dev/null) || fail "the sums do not check"
}

assets_refuse_when_dist_holds_a_sixth_archive() {
  # Arrange
  local d
  d="$(dist)"
  cp "$d/droidless-1.2.3-linux-arm64.tar.gz" "$d/droidless-1.2.3-linux-riscv64.tar.gz"
  # Act
  exits 1 "$assets" 1.2.3 "$d" "$installers"
  # Assert
  case "$(cat "$err")" in *droidless-1.2.3-linux-riscv64.tar.gz*) ;; *) fail "it said: $(cat "$err")" ;; esac
  [ ! -e "$d/SHA256SUMS" ] || fail "it wrote SHA256SUMS"
}

assets_refuse_when_dist_holds_a_stray_file() {
  # Arrange
  local d stray
  for stray in notes.txt .DS_Store droidless-1.2.3-linux-arm64.tar.gz.sig; do
    d="$(dist)"
    : > "$d/$stray"
    # Act
    exits 1 "$assets" 1.2.3 "$d" "$installers"
    # Assert
    case "$(cat "$err")" in *"$stray"*) ;; *) fail "it said: $(cat "$err")" ;; esac
    [ ! -e "$d/SHA256SUMS" ] || fail "it wrote SHA256SUMS"
  done
  d="$(dist)"
  mkdir "$d/leftover"
  exits 1 "$assets" 1.2.3 "$d" "$installers"
  case "$(cat "$err")" in *leftover*) ;; *) fail "it said: $(cat "$err")" ;; esac
}

assets_accept_the_second_run_when_dist_holds_the_first_runs_assets() {
  # Arrange
  local d
  d="$(dist)"
  ok "$assets" 1.2.3 "$d" "$installers"
  # Act, Assert
  ok "$assets" 1.2.3 "$d" "$installers"
}

assets_refuse_when_an_archive_is_missing() {
  # Arrange
  local d
  d="$(dist)"
  rm "$d/droidless-1.2.3-windows-x86_64.zip"
  # Act
  exits 1 "$assets" 1.2.3 "$d" "$installers"
  # Assert
  case "$(cat "$err")" in *"expected"*droidless-1.2.3-windows-x86_64.zip*) ;; *) fail "it said: $(cat "$err")" ;; esac
  [ ! -e "$d/SHA256SUMS" ] || fail "it wrote SHA256SUMS"
}

assets_refuse_when_an_installer_is_missing() {
  # Arrange
  local d empty
  d="$(dist)"
  empty="$(tmpdir)"
  # Act
  exits 1 "$assets" 1.2.3 "$d" "$empty"
  # Assert
  case "$(cat "$err")" in *"no install.sh in $empty"*) ;; *) fail "it said: $(cat "$err")" ;; esac
}

run_tests \
  assets_write_seven_sums_and_both_installers_when_dist_is_complete \
  assets_refuse_when_dist_holds_a_sixth_archive \
  assets_refuse_when_dist_holds_a_stray_file \
  assets_accept_the_second_run_when_dist_holds_the_first_runs_assets \
  assets_refuse_when_an_archive_is_missing \
  assets_refuse_when_an_installer_is_missing
