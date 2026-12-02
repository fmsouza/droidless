#!/usr/bin/env bash
# scripts/install.sh, run under dash when present (else sh) against a file:// release built with
# package-release.sh from stub binaries, with a PATH of symlinks to the tools it needs only and HOME
# and TMPDIR in the test's own directory (M10 D9, pre-flight 5, 25).
#   bash scripts/tests/install.test.sh
# shellcheck disable=SC2329 # the tests are called by name, through run_tests.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
# shellcheck source=scripts/tests/lib.sh
. "$here/lib.sh"
# shellcheck source=scripts/tests/packaging.sh
. "$here/packaging.sh"
install_sh="$scripts_dir/install.sh"
sh_bin="$(command -v dash || command -v sh)"
next_line="next: droidless --help, or https://github.com/fmsouza/droidless/blob/main/docs/get-started.md"

sums() {
  if command -v sha256sum > /dev/null 2>&1; then sha256sum "$@"; else shasum -a 256 "$@"; fi
}

# The test's directories: $t, the release $rel, $home, $scratch (TMPDIR) and $tools (the PATH).
setup() {
  t="$(tmpdir)"
  rel="$t/rel" home="$t/home" scratch="$t/tmp"
  mkdir -p "$rel" "$home" "$scratch" "$t/tools"
  tools="$t/tools"
  local c p
  for c in uname mktemp cp mv rm rmdir mkdir chmod tar gzip awk grep ls sha256sum shasum stat id cat curl; do
    p="$(command -v "$c" 2> /dev/null || true)"
    case "$p" in /*) ln -s "$p" "$tools/$c" ;; esac
  done
}

# release <version> [latest]: the four tarballs of <version>, each a stub printing
# "droidless <version> <os> <arch>" with a licence of crate v<version>, and their SHA256SUMS, at
# $rel/download/v<version>/ (and $rel/latest/download/). Built once per run, then copied.
release() {
  local v="$1" cache d pair os arch
  cache="$(dirname "$test_dir")/releases/v$v"
  if [ ! -d "$cache" ]; then
    d="$(tmpdir)"
    mkdir -p "$d/out"
    for pair in linux:x86_64 linux:arm64 macos:x86_64 macos:arm64; do
      os="${pair%%:*}" arch="${pair##*:}"
      printf '#!/bin/sh\necho "droidless %s %s %s"\n' "$v" "$os" "$arch" > "$d/droidless"
      chmod 755 "$d/droidless"
      "$scripts_dir/package-release.sh" "$os" "$arch" "$v" "$d/droidless" "$(licences_dir "v$v")" "$d/out" > /dev/null
    done
    (cd "$d/out" && sums droidless-*.tar.gz) > "$d/out/SHA256SUMS"
    mkdir -p "$(dirname "$cache")"
    mv "$d/out" "$cache"
  fi
  mkdir -p "$rel/download"
  rm -rf "$rel/download/v$v"
  cp -R "$cache" "$rel/download/v$v"
  if [ "${2:-}" = latest ]; then
    rm -rf "$rel/latest"
    mkdir -p "$rel/latest"
    cp -R "$cache" "$rel/latest/download"
  fi
}

# inst [VAR=value...] [-- <argument>...]: runs install.sh with nothing but the test's environment
# (Linux x86_64, the file:// release) and the given variables.
inst() {
  local vars=()
  while [ $# -gt 0 ] && [ "$1" != -- ]; do
    vars+=("$1")
    shift
  done
  [ $# -eq 0 ] || shift
  env -i HOME="$home" TMPDIR="$scratch" DROIDLESS_RELEASE_BASE="file://$rel" DROIDLESS_UNAME_S=Linux \
    DROIDLESS_UNAME_M=x86_64 PATH="$tools" ${vars[@]+"${vars[@]}"} "$sh_bin" "$install_sh" "$@"
}

# A tool of the test's own, first on the tool PATH: stub <name> <body>.
stub() {
  rm -f "$tools/$1"
  printf '#!/bin/sh\n%s\n' "$2" > "$tools/$1"
  chmod 755 "$tools/$1"
}

# Fails unless <prefix> holds droidless <version> for <os> <arch> and no installer leftovers.
installed() {
  local p="$1" v="$2" os="${3:-linux}" arch="${4:-x86_64}" f
  [ "$("$p/bin/droidless")" = "droidless $v $os $arch" ] || fail "bin/droidless: $("$p/bin/droidless" 2>&1)"
  [ "$(cat "$p/share/droidless/VERSION")" = "$v" ] || fail "VERSION: $(cat "$p/share/droidless/VERSION")"
  [ -f "$p/share/droidless/licenses/crates/v$v/LICENSE-MIT" ] || fail "the licences of $v are not installed"
  for f in "$p/share"/.droidless* "$p/bin"/.droidless*; do
    [ ! -e "$f" ] || fail "left behind: $f"
  done
  [ -z "$(ls -A "$scratch")" ] || fail "left in TMPDIR: $(ls -A "$scratch")"
}

# Nothing was written: no prefix, an empty HOME and TMPDIR.
nothing_written() {
  [ ! -e "$1" ] || fail "$1 was created"
  [ -z "$(ls -A "$home")" ] || fail "HOME holds $(ls -A "$home")"
  [ -z "$(ls -A "$scratch")" ] || fail "TMPDIR holds $(ls -A "$scratch")"
}

# The mode and the bytes of each path under <dir>, as a listing to compare.
# shellcheck disable=SC2012 # ls -ld prints the mode alike on GNU and BSD; the names are the test's.
snapshot() {
  local f
  (cd "$1" && find . | LC_ALL=C sort) | while IFS= read -r f; do
    printf '%s %s ' "$f" "$(ls -ld "$1/$f" | cut -c1-10)"
    if [ -f "$1/$f" ]; then cksum < "$1/$f"; else echo; fi
  done
}

said() {
  grep -qxF -- "$2" "$1" || fail "no line '$2' in: $(cat "$1")"
}

installs_the_latest_when_no_version_is_given() {
  # Arrange
  setup
  release 1.2.3 latest
  local p="$t/p"
  # Act
  ok inst DROIDLESS_PREFIX="$p" PATH="$p/bin:$tools"
  # Assert
  installed "$p" 1.2.3
  said "$out" "downloading droidless-1.2.3-linux-x86_64.tar.gz"
  # shellcheck disable=SC2012 # as in snapshot.
  [ "$(ls -ld "$p/share/droidless" | cut -c1-10)" = drwx------ ] || fail "the data directory is not private"
  said "$out" "droidless 1.2.3 installed to $p/bin/droidless"
  [ "$(tail -n 1 "$out")" = "$next_line" ] || fail "the last line is: $(tail -n 1 "$out")"
  [ ! -s "$err" ] || fail "stderr: $(cat "$err")"
}

installs_the_pinned_version_when_droidless_version_has_a_v() {
  # Arrange
  setup
  release 1.2.3 latest
  release 1.3.0
  local p="$t/p"
  # Act
  ok inst DROIDLESS_VERSION=v1.3.0 PATH="$p/bin:$tools" -- --prefix "$p"
  # Assert
  installed "$p" 1.3.0
  said "$out" "droidless 1.3.0 installed to $p/bin/droidless"
}

installs_with_cp_when_curl_and_wget_are_absent_and_the_base_is_file() {
  # Arrange
  setup
  release 1.2.3 latest
  rm -f "$tools/curl" "$tools/wget"
  local p="$t/p"
  # Act
  ok inst DROIDLESS_PREFIX="$p" PATH="$p/bin:$tools"
  # Assert
  installed "$p" 1.2.3
}

refuses_the_release_base_when_it_is_http() {
  # Arrange
  setup
  release 1.2.3 latest
  local p="$t/p" base
  for base in http://example.invalid/releases ftp://example.invalid/releases "$rel"; do
    # Act
    exits 1 inst DROIDLESS_PREFIX="$p" DROIDLESS_RELEASE_BASE="$base"
    # Assert
    said "$err" "install.sh: the release base must start with https:// or file://, not $base"
    nothing_written "$p"
  done
}

installs_the_latest_when_it_is_a_pre_release() {
  # Arrange
  setup
  release 0.0.0-dev latest
  local p="$t/p"
  # Act
  ok inst DROIDLESS_PREFIX="$p" PATH="$p/bin:$tools"
  # Assert
  installed "$p" 0.0.0-dev
  said "$out" "droidless 0.0.0-dev installed to $p/bin/droidless"
}

replaces_nothing_when_the_archive_is_truncated() {
  # Arrange
  setup
  release 1.2.3 latest
  release 1.3.0
  local p="$t/p" a="$rel/download/v1.3.0/droidless-1.3.0-linux-x86_64.tar.gz" want before
  ok inst DROIDLESS_PREFIX="$p" DROIDLESS_VERSION=1.2.3
  before="$(snapshot "$p")"
  want="$(sums "$a" | cut -d ' ' -f 1)"
  head -c 300 "$a" > "$t/half" && mv "$t/half" "$a"
  # Act
  exits 1 inst DROIDLESS_PREFIX="$p" DROIDLESS_VERSION=1.3.0
  # Assert
  grep -qF "install.sh: sha256 mismatch for droidless-1.3.0-linux-x86_64.tar.gz (got $(sums "$a" | cut -d ' ' -f 1), want $want); nothing was installed" "$err" \
    || fail "stderr: $(cat "$err")"
  [ "$(snapshot "$p")" = "$before" ] || fail "the prefix changed"
  installed "$p" 1.2.3
}

refuses_when_sha256sums_does_not_list_the_archive() {
  # Arrange
  setup
  release 1.3.0
  local p="$t/p" sums_file="$rel/download/v1.3.0/SHA256SUMS"
  grep -v linux-x86_64 "$sums_file" > "$t/sums" && mv "$t/sums" "$sums_file"
  # Act
  exits 1 inst DROIDLESS_PREFIX="$p" DROIDLESS_VERSION=1.3.0
  # Assert
  said "$err" "install.sh: SHA256SUMS does not list droidless-1.3.0-linux-x86_64.tar.gz"
  nothing_written "$p"
}

keeps_the_vault_and_the_sdk_when_upgrading() {
  # Arrange
  setup
  release 1.2.3 latest
  release 1.3.0
  local p="$t/p" data before
  data="$p/share/droidless"
  ok inst DROIDLESS_PREFIX="$p" DROIDLESS_VERSION=1.2.3
  mkdir -m 700 "$data/vault"
  printf 'sealed\n' > "$data/vault/x"
  chmod 600 "$data/vault/x"
  mkdir -p "$data/sdk"
  printf 'platform\n' > "$data/sdk/y"
  chmod 640 "$data/sdk/y"
  before="$(snapshot "$data/vault"; snapshot "$data/sdk")"
  # Act
  ok inst DROIDLESS_PREFIX="$p" DROIDLESS_VERSION=1.3.0
  # Assert
  installed "$p" 1.3.0
  [ "$(snapshot "$data/vault"; snapshot "$data/sdk")" = "$before" ] || fail "the vault or the SDK changed"
  # shellcheck disable=SC2012 # as in snapshot.
  [ "$(ls -ld "$data/vault" | cut -c1-10)" = drwx------ ] || fail "the vault's mode changed"
  [ ! -e "$data/licenses/crates/v1.2.3" ] || fail "the old licences are still there"
}

# A mv in $t/mv, to put first on the tool PATH: the first call whose last argument is <target>
# fails (fail) or sends TERM to install.sh and then moves (term); every call's last argument is
# written to $t/mv.log, and every other call goes to the real mv. It needs no permission trick,
# so it holds when the test runs as root (pre-flight 5).
mv_stub() {
  local real_mv act
  real_mv="$(command -v mv)"
  # shellcheck disable=SC2016 # the stub's own variable, expanded when it runs.
  case "$2" in
    fail) act='exit 1' ;;
    term) act='kill -TERM "$PPID"' ;;
  esac
  mkdir -p "$t/mv"
  # shellcheck disable=SC2016 # the stub's own variables, expanded when it runs.
  printf '#!/bin/sh\nfor a; do last="$a"; done\nprintf "%%s\\n" "$last" >> "%s"\nif [ "$last" = "%s" ] && [ ! -e "%s" ]; then\n  : > "%s"\n  %s\nfi\nexec "%s" "$@"\n' \
    "$t/mv.log" "$1" "$t/mv.once" "$t/mv.once" "$act" "$real_mv" > "$t/mv/mv"
  chmod 755 "$t/mv/mv"
}

# Installs 1.2.3 into $p with a vault beside it, and keeps its snapshot in $before.
installed_with_a_vault() {
  p="$t/p" data="$t/p/share/droidless"
  ok inst DROIDLESS_PREFIX="$p" DROIDLESS_VERSION=1.2.3
  mkdir -m 700 "$data/vault"
  printf 'sealed\n' > "$data/vault/x"
  chmod 600 "$data/vault/x"
  before="$(snapshot "$p")"
}

keeps_the_vault_when_the_install_fails_after_the_swap() {
  # Arrange
  setup
  release 1.2.3 latest
  release 1.3.0
  installed_with_a_vault
  mv_stub "$p/bin/droidless" fail
  # Act
  exits 1 inst DROIDLESS_PREFIX="$p" DROIDLESS_VERSION=1.3.0 PATH="$t/mv:$tools"
  # Assert
  grep -qxF "$p/bin/droidless" "$t/mv.log" || fail "the final rename was not tried: $(cat "$t/mv.log" 2> /dev/null)"
  said "$err" "install.sh: could not install $p/bin/droidless"
  [ "$(snapshot "$p")" = "$before" ] || fail "the prefix was not put back: $(snapshot "$p")"
  installed "$p" 1.2.3
}

keeps_the_old_files_when_the_swap_fails_halfway() {
  # Arrange
  setup
  release 1.2.3 latest
  release 1.3.0
  installed_with_a_vault
  # VERSION is swapped and the old licenses/ are aside when the new ones fail to move in.
  mv_stub "$data/licenses" fail
  # Act
  exits 1 inst DROIDLESS_PREFIX="$p" DROIDLESS_VERSION=1.3.0 PATH="$t/mv:$tools"
  # Assert
  said "$err" "install.sh: could not install $data/licenses"
  [ "$(snapshot "$p")" = "$before" ] || fail "the prefix was not put back: $(snapshot "$p")"
  installed "$p" 1.2.3
}

puts_the_old_files_back_when_a_signal_comes_during_the_swap() {
  # Arrange
  setup
  release 1.2.3 latest
  release 1.3.0
  installed_with_a_vault
  mv_stub "$data/licenses" term
  # Act
  exits 1 inst DROIDLESS_PREFIX="$p" DROIDLESS_VERSION=1.3.0 PATH="$t/mv:$tools"
  # Assert
  [ -e "$t/mv.once" ] || fail "the signal was not sent"
  [ "$(snapshot "$p")" = "$before" ] || fail "the prefix was not put back: $(snapshot "$p")"
  installed "$p" 1.2.3
}

refuses_when_bin_droidless_is_a_link_to_a_directory() {
  # Arrange
  setup
  release 1.2.3 latest
  local p="$t/p"
  mkdir -p "$p/bin" "$t/elsewhere"
  ln -s "$t/elsewhere" "$p/bin/droidless"
  # Act
  exits 1 inst DROIDLESS_PREFIX="$p"
  # Assert
  said "$err" "install.sh: $p/bin/droidless is a directory"
  [ -z "$(ls -A "$t/elsewhere")" ] || fail "written into the link's directory: $(ls -A "$t/elsewhere")"
  [ "$(find "$p" -mindepth 1 | LC_ALL=C sort | tr '\n' ' ')" = "$p/bin $p/bin/droidless " ] \
    || fail "the prefix holds $(find "$p" -mindepth 1)"
}

warns_naming_the_other_when_another_droidless_is_earlier_on_path() {
  # Arrange
  setup
  release 1.2.3 latest
  local p="$t/p" other="$t/other" before warning
  mkdir "$other"
  printf '#!/bin/sh\n: > "%s"\n' "$t/ran" > "$other/droidless"
  chmod 755 "$other/droidless"
  before="$(snapshot "$other")"
  warning="$(printf 'install.sh: warning: %s comes first on your PATH, so "droidless" runs it, not %s \342\200\224 remove it, or put %s before its directory on PATH' \
    "$other/droidless" "$p/bin/droidless" "$p/bin")"
  # Act
  ok inst DROIDLESS_PREFIX="$p" PATH="$other:$p/bin:$tools"
  # Assert
  said "$err" "$warning"
  [ "$(snapshot "$other")" = "$before" ] || fail "the other droidless changed"
  [ ! -e "$t/ran" ] || fail "the other droidless was run"
  installed "$p" 1.2.3
}

warns_of_nothing_when_the_prefix_comes_before_another_droidless() {
  # Arrange
  setup
  release 1.2.3 latest
  local p="$t/p" other="$t/other"
  mkdir "$other"
  printf '#!/bin/sh\n: > "%s"\n' "$t/ran" > "$other/droidless"
  chmod 755 "$other/droidless"
  # Act
  ok inst DROIDLESS_PREFIX="$p" PATH="$p/bin:$other:$tools"
  # Assert
  [ ! -s "$err" ] || fail "stderr: $(cat "$err")"
  [ ! -e "$t/ran" ] || fail "the other droidless was run"
}

warns_of_nothing_when_the_earlier_droidless_is_a_link_to_the_installed_one() {
  # Arrange
  setup
  release 1.2.3 latest
  local p="$t/p" other="$t/other"
  mkdir "$other"
  ln -s "$p/bin/droidless" "$other/droidless"
  # Act
  ok inst DROIDLESS_PREFIX="$p" PATH="$other:$p/bin:$tools"
  # Assert
  [ ! -s "$err" ] || fail "stderr: $(cat "$err")"
}

prints_no_path_hint_when_the_prefix_is_on_path() {
  # Arrange
  setup
  release 1.2.3 latest
  local p="$t/p"
  # Act
  ok inst DROIDLESS_PREFIX="$p" PATH="$tools:$p/bin"
  # Assert
  ! grep -q -e 'export PATH=' -e 'not on PATH' "$out" || fail "a PATH hint: $(cat "$out")"
}

finds_the_prefix_on_path_when_the_entry_ends_with_a_slash() {
  # Arrange
  setup
  release 1.2.3 latest
  local p="$t/p"
  # Act
  ok inst DROIDLESS_PREFIX="$p" PATH="$p/bin/:$tools"
  # Assert
  ! grep -q -e 'export PATH=' -e 'not on PATH' "$out" || fail "a PATH hint: $(cat "$out")"
  [ ! -s "$err" ] || fail "stderr: $(cat "$err")"
}

prints_the_export_line_when_the_prefix_is_not_on_path() {
  # Arrange
  setup
  release 1.2.3 latest
  local p="$t/p"
  # Act
  ok inst DROIDLESS_PREFIX="$p" SHELL=/bin/zsh
  # Assert
  said "$out" "$p/bin is not on PATH in this shell. Run:"
  said "$out" "  export PATH=\"$p/bin:\$PATH\""
  said "$out" "and add that line to $home/.zshrc."
  [ "$(tail -n 1 "$out")" = "$next_line" ] || fail "the last line is: $(tail -n 1 "$out")"
}

installs_when_the_prefix_holds_a_space() {
  # Arrange
  setup
  release 1.2.3 latest
  local p="$t/my prefix"
  # Act
  ok inst DROIDLESS_PREFIX="$p" PATH="$p/bin:$tools"
  # Assert
  installed "$p" 1.2.3
  said "$out" "droidless 1.2.3 installed to $p/bin/droidless"
  ! grep -q 'not on PATH' "$out" || fail "a PATH hint: $(cat "$out")"
}

prints_the_prefix_as_it_is_when_it_holds_a_backslash() {
  # Arrange
  setup
  release 1.2.3 latest
  local p="$t/back\slash\n"
  # Act
  ok inst DROIDLESS_PREFIX="$p" SHELL=/bin/sh
  # Assert
  installed "$p" 1.2.3
  said "$out" "droidless 1.2.3 installed to $p/bin/droidless"
  said "$out" "  export PATH=\"$p/bin:\$PATH\""
}

picks_arm64_when_rosetta_reports_x86_64_on_a_mac() {
  # Arrange
  setup
  release 1.2.3 latest
  local p="$t/p"
  stub sysctl '[ "$*" = "-n hw.optional.arm64" ] || exit 1; echo 1'
  # Act
  ok inst DROIDLESS_PREFIX="$p" DROIDLESS_UNAME_S=Darwin DROIDLESS_UNAME_M=x86_64
  # Assert
  installed "$p" 1.2.3 macos arm64
}

refuses_on_a_mac_when_root_runs_it_with_another_users_home() {
  # Arrange
  setup
  release 1.2.3 latest
  local real_id
  real_id="$(command -v id)"
  stub id "if [ \"\$*\" = -u ]; then echo 0; else exec \"$real_id\" \"\$@\"; fi"
  stub sysctl 'exit 1'
  # HOME must be another user's, as when the test itself runs as root.
  if [ "$(id -u)" = 0 ]; then chown 12345 "$home"; fi
  # Act
  exits 1 inst DROIDLESS_UNAME_S=Darwin DROIDLESS_UNAME_M=arm64
  # Assert
  said "$err" "install.sh: this runs as root, and $home is another user's: run it without sudo (it needs none), or set DROIDLESS_PREFIX"
  nothing_written "$home/.local"
}

installs_on_a_mac_when_root_names_a_prefix() {
  # Arrange
  setup
  release 1.2.3 latest
  local p="$t/p" real_id
  real_id="$(command -v id)"
  stub id "if [ \"\$*\" = -u ]; then echo 0; else exec \"$real_id\" \"\$@\"; fi"
  stub sysctl 'exit 1'
  if [ "$(id -u)" = 0 ]; then chown 12345 "$home"; fi
  # Act
  ok inst DROIDLESS_PREFIX="$p" DROIDLESS_UNAME_S=Darwin DROIDLESS_UNAME_M=arm64
  # Assert
  installed "$p" 1.2.3 macos arm64
  [ -z "$(ls -A "$home")" ] || fail "HOME holds $(ls -A "$home")"
}

refuses_the_architecture_when_uname_reports_riscv64() {
  # Arrange
  setup
  release 1.2.3 latest
  local p="$t/p"
  # Act
  exits 1 inst DROIDLESS_PREFIX="$p" DROIDLESS_UNAME_M=riscv64
  # Assert
  said "$err" "install.sh: unsupported architecture riscv64: droidless releases are for x86_64 and arm64"
  nothing_written "$p"
}

refuses_the_system_when_uname_reports_freebsd() {
  # Arrange
  setup
  release 1.2.3 latest
  local p="$t/p"
  # Act
  exits 1 inst DROIDLESS_PREFIX="$p" DROIDLESS_UNAME_S=FreeBSD
  # Assert
  said "$err" "install.sh: unsupported system FreeBSD: droidless releases are for Linux and macOS (install.ps1 is for Windows)"
  nothing_written "$p"
}

refuses_the_version_when_it_is_not_a_version() {
  # Arrange
  setup
  release 1.2.3 latest
  local p="$t/p" v
  for v in 1.2 ../1.2.3 "1.2.3/../x" "1.2.3
1.2.3"; do
    # Act
    exits 1 inst DROIDLESS_PREFIX="$p" DROIDLESS_VERSION="$v"
    # Assert
    grep -qF "install.sh: DROIDLESS_VERSION" "$err" || fail "for '$v': $(cat "$err")"
    nothing_written "$p"
  done
}

runs_nothing_when_the_script_is_truncated() {
  # Arrange
  setup
  release 1.2.3 latest
  local p="$t/p" lines
  lines="$(wc -l < "$install_sh" | tr -d ' ')"
  [ "$(tail -n 1 "$install_sh")" = 'main "$@"' ] || fail "install.sh does not end with main \"\$@\""
  # Act
  head -n "$((lines / 2))" "$install_sh" | env -i HOME="$home" TMPDIR="$scratch" DROIDLESS_RELEASE_BASE="file://$rel" \
    DROIDLESS_UNAME_S=Linux DROIDLESS_UNAME_M=x86_64 DROIDLESS_PREFIX="$p" PATH="$tools" "$sh_bin" > "$out" 2> "$err" || true
  # Assert
  nothing_written "$p"
}

fetches_over_https_only_when_the_base_is_https() {
  # Arrange
  setup
  release 1.2.3 latest
  local p="$t/p"
  # A curl that serves https://rel.test/ from the release directory and writes down what it was asked.
  stub curl "printf '%s\\n' \"\$*\" >> '$t/curl.log'
o='' u=''
while [ \$# -gt 0 ]; do case \"\$1\" in -o) o=\"\$2\"; shift 2 ;; https://rel.test/*) u=\"\${1#https://rel.test/}\"; shift ;; *) shift ;; esac; done
cp '$rel'/\"\$u\" \"\$o\""
  # Act
  ok inst DROIDLESS_PREFIX="$p" DROIDLESS_RELEASE_BASE=https://rel.test
  # Assert
  installed "$p" 1.2.3
  [ "$(grep -c -e "--proto =https --tlsv1.2" "$t/curl.log")" = "$(wc -l < "$t/curl.log" | tr -d ' ')" ] \
    || fail "a fetch is not https only: $(cat "$t/curl.log")"
  grep -q 'https://rel.test/latest/download/SHA256SUMS$' "$t/curl.log" || fail "latest was not resolved: $(cat "$t/curl.log")"
  grep -q 'https://rel.test/download/v1.2.3/SHA256SUMS$' "$t/curl.log" || fail "the sums were not pinned: $(cat "$t/curl.log")"
  grep -q 'https://rel.test/download/v1.2.3/droidless-1.2.3-linux-x86_64.tar.gz$' "$t/curl.log" \
    || fail "the archive is not the pinned one: $(cat "$t/curl.log")"
}

# A GNU wget, the only fetcher, that serves https://rel.test/ from the release directory, writes
# down its locale and arguments in $t/wget.log, and logs its requests to stderr as `wget -S` does.
# <mode> shapes the archive's download: none; https (an absolute https:// Location, then a relative
# one); http (a Location to http://); retry (a second try, logged as `(try: 2)`); vt (a Location
# whose http:// hides behind a vertical tab, the request lines all https). Or every download:
# silent (no request line logged, as under a quiet wgetrc); broken (fails before any request).
gnu_wget() {
  local body
  rm -f "$tools/curl"
  # shellcheck disable=SC2016 # the stub's own variables, expanded when it runs.
  body='[ "$*" != --version ] || { echo "GNU Wget 1.24.5 built on linux-gnu."; exit 0; }
printf "LC_ALL=%s %s\n" "${LC_ALL-unset}" "$*" >> "@LOG@"
case "@MODE@" in
  broken) echo "wget: unrecognized option --no-config" >&2; exit 2 ;;
esac
o="" u=""
while [ $# -gt 0 ]; do case "$1" in -O) o="$2"; shift 2 ;; https://rel.test/*) u="$1"; shift ;; *) shift ;; esac; done
req() { [ "@MODE@" = silent ] || printf -- "--2026-12-02 10:00:00--  %s\n" "$1" >&2; }
req "$u"
case "@MODE@:$u" in
  https:*.tar.gz)
    printf "  HTTP/1.1 302 Found\n  Location: https://objects.rel.test/a [following]\n" >&2
    req https://objects.rel.test/a
    printf "  HTTP/1.1 302 Found\n  Location: /b [following]\n" >&2
    req https://objects.rel.test/b ;;
  http:*.tar.gz)
    printf "  HTTP/1.1 302 Found\n  Location: http://objects.rel.test/a [following]\n" >&2
    req http://objects.rel.test/a ;;
  retry:*.tar.gz)
    printf "Read error at byte 100 (Connection reset by peer). Retrying.\n\n" >&2
    req "(try: 2)  $u" ;;
  vt:*.tar.gz)
    printf "  HTTP/1.1 302 Found\n  Location:\vhttp://objects.rel.test/a\n" >&2
    req https://objects.rel.test/a ;;
esac
printf "  HTTP/1.1 200 OK\n" >&2
cp "@REL@/${u#https://rel.test/}" "$o"'
  body="${body//@LOG@/$t/wget.log}"
  body="${body//@REL@/$rel}"
  stub wget "${body//@MODE@/$1}"
}

fetches_with_gnu_wget_when_curl_is_absent_and_the_base_is_https() {
  # Arrange
  setup
  release 1.2.3 latest
  local p="$t/p"
  gnu_wget none
  # Act
  ok inst DROIDLESS_PREFIX="$p" DROIDLESS_RELEASE_BASE=https://rel.test LC_ALL=tr_TR.UTF-8 LANG=tr_TR.UTF-8
  # Assert
  installed "$p" 1.2.3
  [ "$(wc -l < "$t/wget.log" | tr -d ' ')" = 3 ] || fail "not three downloads: $(cat "$t/wget.log")"
  [ "$(grep -c -e "^LC_ALL=C --no-config --tries=1 --https-only --secure-protocol=TLSv1_2 -S " "$t/wget.log")" = 3 ] \
    || fail "a fetch is not https only, single-try, configless, in the C locale and logged: $(cat "$t/wget.log")"
}

installs_when_every_redirect_wget_follows_is_https() {
  # Arrange
  setup
  release 1.2.3 latest
  local p="$t/p"
  gnu_wget https
  # Act
  ok inst DROIDLESS_PREFIX="$p" DROIDLESS_RELEASE_BASE=https://rel.test
  # Assert
  installed "$p" 1.2.3
}

installs_when_wget_logs_a_second_try_of_an_https_request() {
  # Arrange
  setup
  release 1.2.3 latest
  local p="$t/p"
  gnu_wget retry
  # Act
  ok inst DROIDLESS_PREFIX="$p" DROIDLESS_RELEASE_BASE=https://rel.test
  # Assert
  installed "$p" 1.2.3
}

refuses_the_download_when_wget_is_redirected_to_http() {
  # Arrange
  setup
  release 1.2.3 latest
  local p="$t/p"
  gnu_wget http
  # Act
  exits 1 inst DROIDLESS_PREFIX="$p" DROIDLESS_RELEASE_BASE=https://rel.test
  # Assert
  said "$err" "install.sh: could not confirm that every request wget made for https://rel.test/download/v1.2.3/droidless-1.2.3-linux-x86_64.tar.gz was https://; nothing was installed"
  nothing_written "$p"
}

refuses_the_download_when_a_location_hides_http_behind_a_vertical_tab() {
  # Arrange
  setup
  release 1.2.3 latest
  local p="$t/p"
  gnu_wget vt
  # Act
  exits 1 inst DROIDLESS_PREFIX="$p" DROIDLESS_RELEASE_BASE=https://rel.test
  # Assert
  said "$err" "install.sh: could not confirm that every request wget made for https://rel.test/download/v1.2.3/droidless-1.2.3-linux-x86_64.tar.gz was https://; nothing was installed"
  nothing_written "$p"
}

refuses_the_download_when_wget_logs_no_request() {
  # Arrange
  setup
  release 1.2.3 latest
  local p="$t/p"
  gnu_wget silent
  # Act
  exits 1 inst DROIDLESS_PREFIX="$p" DROIDLESS_RELEASE_BASE=https://rel.test
  # Assert
  said "$err" "install.sh: could not confirm that every request wget made for https://rel.test/latest/download/SHA256SUMS was https://; nothing was installed"
  nothing_written "$p"
}

says_it_could_not_download_when_wget_fails_before_any_request() {
  # Arrange
  setup
  release 1.2.3 latest
  local p="$t/p"
  gnu_wget broken
  # Act
  exits 1 inst DROIDLESS_PREFIX="$p" DROIDLESS_RELEASE_BASE=https://rel.test
  # Assert
  said "$err" "install.sh: could not download https://rel.test/latest/download/SHA256SUMS"
  nothing_written "$p"
}

refuses_busybox_wget_when_the_base_is_https() {
  # Arrange
  setup
  local p="$t/p"
  rm -f "$tools/curl"
  stub wget "printf '%s\\n' \"\$*\" >> '$t/wget.log'
echo 'wget: unrecognized option: version' >&2
echo 'BusyBox v1.37.0 (2025-01-17 18:12:01 UTC) multi-call binary.' >&2
exit 1"
  # Act
  exits 1 inst DROIDLESS_PREFIX="$p" DROIDLESS_RELEASE_BASE=https://rel.test
  # Assert
  said "$err" "install.sh: an https:// release base needs curl or GNU wget (BusyBox wget cannot be held to https:// and TLS 1.2)"
  [ "$(cat "$t/wget.log")" = --version ] || fail "wget was asked to fetch: $(cat "$t/wget.log")"
  nothing_written "$p"
}

refuses_when_neither_sha256sum_nor_shasum_is_there() {
  # Arrange
  setup
  release 1.2.3 latest
  local p="$t/p"
  rm -f "$tools/sha256sum" "$tools/shasum"
  # Act
  exits 1 inst DROIDLESS_PREFIX="$p"
  # Assert
  said "$err" "install.sh: needs sha256sum or shasum to verify the download"
  nothing_written "$p"
}

echo "install.sh runs under $sh_bin"
run_tests \
  installs_the_latest_when_no_version_is_given \
  installs_the_pinned_version_when_droidless_version_has_a_v \
  installs_with_cp_when_curl_and_wget_are_absent_and_the_base_is_file \
  refuses_the_release_base_when_it_is_http \
  installs_the_latest_when_it_is_a_pre_release \
  replaces_nothing_when_the_archive_is_truncated \
  refuses_when_sha256sums_does_not_list_the_archive \
  keeps_the_vault_and_the_sdk_when_upgrading \
  keeps_the_vault_when_the_install_fails_after_the_swap \
  keeps_the_old_files_when_the_swap_fails_halfway \
  puts_the_old_files_back_when_a_signal_comes_during_the_swap \
  refuses_when_bin_droidless_is_a_link_to_a_directory \
  warns_naming_the_other_when_another_droidless_is_earlier_on_path \
  warns_of_nothing_when_the_prefix_comes_before_another_droidless \
  warns_of_nothing_when_the_earlier_droidless_is_a_link_to_the_installed_one \
  prints_no_path_hint_when_the_prefix_is_on_path \
  finds_the_prefix_on_path_when_the_entry_ends_with_a_slash \
  prints_the_export_line_when_the_prefix_is_not_on_path \
  installs_when_the_prefix_holds_a_space \
  prints_the_prefix_as_it_is_when_it_holds_a_backslash \
  picks_arm64_when_rosetta_reports_x86_64_on_a_mac \
  refuses_on_a_mac_when_root_runs_it_with_another_users_home \
  installs_on_a_mac_when_root_names_a_prefix \
  refuses_the_architecture_when_uname_reports_riscv64 \
  refuses_the_system_when_uname_reports_freebsd \
  refuses_the_version_when_it_is_not_a_version \
  runs_nothing_when_the_script_is_truncated \
  fetches_over_https_only_when_the_base_is_https \
  fetches_with_gnu_wget_when_curl_is_absent_and_the_base_is_https \
  installs_when_every_redirect_wget_follows_is_https \
  installs_when_wget_logs_a_second_try_of_an_https_request \
  refuses_the_download_when_wget_is_redirected_to_http \
  refuses_the_download_when_a_location_hides_http_behind_a_vertical_tab \
  refuses_the_download_when_wget_logs_no_request \
  says_it_could_not_download_when_wget_fails_before_any_request \
  refuses_busybox_wget_when_the_base_is_https \
  refuses_when_neither_sha256sum_nor_shasum_is_there
