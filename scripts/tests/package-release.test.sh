#!/usr/bin/env bash
# scripts/package-release.sh: the archive's layout, owners and modes, and what its --check refuses
# (M10 D8, pre-flight 26).
#   bash scripts/tests/package-release.test.sh
# shellcheck disable=SC2329 # the tests are called by name, through run_tests.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
# shellcheck source=scripts/tests/lib.sh
. "$here/lib.sh"
# shellcheck source=scripts/tests/packaging.sh
. "$here/packaging.sh"
pkg="$scripts_dir/package-release.sh"

package_writes_the_layout_when_given_a_linux_binary() {
  # Arrange
  local dest archive want got
  dest="$(tmpdir)"
  # Act
  ok "$pkg" linux x86_64 1.2.3 "$(stub_binary)" "$(licences_dir t-linux)" "$dest"
  archive="$(cat "$out")"
  # Assert
  if [ "$(basename "$archive")" != droidless-1.2.3-linux-x86_64.tar.gz ] || [ ! -f "$archive" ]; then fail "it printed $archive"; fi
  got="$(python3 -I - "$archive" <<'PY'
import sys, tarfile
with tarfile.open(sys.argv[1]) as t:
    for m in t.getmembers():
        print(m.name, m.uid, m.gid, oct(m.mode) if m.name.endswith("bin/droidless") else "-")
PY
)"
  want="$(printf '%s\n' \
    'droidless-1.2.3-linux-x86_64 0 0 -' \
    'droidless-1.2.3-linux-x86_64/LICENSE-APACHE 0 0 -' \
    'droidless-1.2.3-linux-x86_64/LICENSE-MIT 0 0 -' \
    'droidless-1.2.3-linux-x86_64/README.md 0 0 -' \
    'droidless-1.2.3-linux-x86_64/bin 0 0 -' \
    'droidless-1.2.3-linux-x86_64/bin/droidless 0 0 0o755' \
    'droidless-1.2.3-linux-x86_64/share 0 0 -' \
    'droidless-1.2.3-linux-x86_64/share/droidless 0 0 -' \
    'droidless-1.2.3-linux-x86_64/share/droidless/VERSION 0 0 -' \
    'droidless-1.2.3-linux-x86_64/share/droidless/licenses 0 0 -' \
    'droidless-1.2.3-linux-x86_64/share/droidless/licenses/README.md 0 0 -' \
    'droidless-1.2.3-linux-x86_64/share/droidless/licenses/crates 0 0 -' \
    'droidless-1.2.3-linux-x86_64/share/droidless/licenses/crates/t-linux 0 0 -' \
    'droidless-1.2.3-linux-x86_64/share/droidless/licenses/crates/t-linux/LICENSE-MIT 0 0 -')"
  [ "$got" = "$want" ] || fail "the entries were: $got"
  ok "$pkg" --check linux x86_64 1.2.3 "$archive"
}

package_writes_a_zip_with_droidless_exe_when_the_os_is_windows() {
  # Arrange
  local dest archive names
  dest="$(tmpdir)"
  # Act
  ok "$pkg" windows x86_64 1.2.3 "$(stub_binary)" "$(licences_dir t-windows)" "$dest"
  archive="$(cat "$out")"
  # Assert
  if [ "$(basename "$archive")" != droidless-1.2.3-windows-x86_64.zip ] || [ ! -f "$archive" ]; then fail "it printed $archive"; fi
  names="$(python3 -I -m zipfile -l "$archive")"
  case "$names" in *droidless-1.2.3-windows-x86_64/bin/droidless.exe*) ;; *) fail "no droidless.exe in: $names" ;; esac
  case "$names" in *"bin/droidless "*) fail "a bin/droidless in a zip: $names" ;; esac
  ok "$pkg" --check windows x86_64 1.2.3 "$archive"
}

package_is_exit_2_when_the_pair_is_windows_arm64() {
  # Arrange
  local dest
  dest="$(tmpdir)"
  # Act
  exits 2 "$pkg" windows arm64 1.2.3 "$(stub_binary)" "$(licences_dir t)" "$dest"
  # Assert
  [ "$(cat "$err")" = "package-release: windows-arm64 is not a release platform" ] || fail "it said: $(cat "$err")"
  [ -z "$(ls "$dest")" ] || fail "it wrote: $(ls "$dest")"
}

check_refuses_an_extra_file_when_the_archive_holds_one() {
  # Arrange
  local dest bad
  dest="$(tmpdir)"
  ok "$pkg" macos arm64 1.2.3 "$(stub_binary)" "$(licences_dir t-macos)" "$dest"
  bad="$dest/bad.tar.gz"
  tamper "$(cat "$out")" "$bad" add .DS_Store
  # Act
  exits 1 "$pkg" --check macos arm64 1.2.3 "$bad"
  # Assert
  case "$(cat "$err")" in *"unexpected: .DS_Store"*) ;; *) fail "it said: $(cat "$err")" ;; esac
}

check_accepts_any_file_when_it_is_under_the_licences_directory() {
  # Arrange
  local dest bad
  dest="$(tmpdir)"
  ok "$pkg" linux arm64 1.2.3 "$(stub_binary)" "$(licences_dir t-linux)" "$dest"
  bad="$dest/more.tar.gz"
  tamper "$(cat "$out")" "$bad" add share/droidless/licenses/musl/COPYING
  # Act, Assert
  ok "$pkg" --check linux arm64 1.2.3 "$bad"
}

check_refuses_an_extra_directory_when_the_archive_holds_one() {
  # Arrange
  local dest bad
  dest="$(tmpdir)"
  ok "$pkg" linux x86_64 1.2.3 "$(stub_binary)" "$(licences_dir t-linux)" "$dest"
  bad="$dest/bad.tar.gz"
  tamper "$(cat "$out")" "$bad" adddir empty
  # Act
  exits 1 "$pkg" --check linux x86_64 1.2.3 "$bad"
  # Assert
  case "$(cat "$err")" in *"unexpected directory: empty"*) ;; *) fail "it said: $(cat "$err")" ;; esac
}

check_refuses_a_file_whose_name_holds_a_space_when_the_zip_holds_one() {
  # Arrange
  local dest bad
  dest="$(tmpdir)"
  ok "$pkg" windows x86_64 1.2.3 "$(stub_binary)" "$(licences_dir t-windows)" "$dest"
  bad="$dest/bad.zip"
  python3 -I - "$(cat "$out")" "$bad" <<'PY'
import sys, zipfile
with zipfile.ZipFile(sys.argv[1]) as a, zipfile.ZipFile(sys.argv[2], "w") as b:
    for i in a.infolist():
        b.writestr(i, a.read(i.filename))
    b.writestr("droidless-1.2.3-windows-x86_64/stray file.txt", "x")
PY
  # Act
  exits 1 "$pkg" --check windows x86_64 1.2.3 "$bad"
  # Assert
  case "$(cat "$err")" in *"unexpected: stray file.txt"*) ;; *) fail "it said: $(cat "$err")" ;; esac
}

check_refuses_the_archive_when_its_version_file_differs() {
  # Arrange
  local dest bad
  dest="$(tmpdir)"
  ok "$pkg" linux x86_64 1.2.3 "$(stub_binary)" "$(licences_dir t-linux)" "$dest"
  bad="$dest/bad.tar.gz"
  tamper "$(cat "$out")" "$bad" version $'1.2.4\n'
  # Act
  exits 1 "$pkg" --check linux x86_64 1.2.3 "$bad"
  # Assert
  case "$(cat "$err")" in *"share/droidless/VERSION"*) ;; *) fail "it said: $(cat "$err")" ;; esac
}

check_refuses_the_archive_when_an_entry_is_not_owned_by_root() {
  # Arrange
  local dest bad
  dest="$(tmpdir)"
  ok "$pkg" linux x86_64 1.2.3 "$(stub_binary)" "$(licences_dir t-linux)" "$dest"
  bad="$dest/bad.tar.gz"
  tamper "$(cat "$out")" "$bad" owner 501
  # Act
  exits 1 "$pkg" --check linux x86_64 1.2.3 "$bad"
  # Assert
  case "$(cat "$err")" in *"bin/droidless is owned by 501:0"*) ;; *) fail "it said: $(cat "$err")" ;; esac
}

run_tests \
  package_writes_the_layout_when_given_a_linux_binary \
  package_writes_a_zip_with_droidless_exe_when_the_os_is_windows \
  package_is_exit_2_when_the_pair_is_windows_arm64 \
  check_refuses_an_extra_file_when_the_archive_holds_one \
  check_accepts_any_file_when_it_is_under_the_licences_directory \
  check_refuses_an_extra_directory_when_the_archive_holds_one \
  check_refuses_a_file_whose_name_holds_a_space_when_the_zip_holds_one \
  check_refuses_the_archive_when_its_version_file_differs \
  check_refuses_the_archive_when_an_entry_is_not_owned_by_root
