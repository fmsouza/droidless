#!/bin/sh
# Installs droidless from a GitHub release (M10 D9). POSIX sh: dash, BusyBox ash, macOS sh.
#   curl -fsSL https://github.com/fmsouza/droidless/releases/latest/download/install.sh | sh
#   install.sh [--prefix <dir>]
# DROIDLESS_PREFIX        where to install (default $HOME/.local): bin/droidless, share/droidless/
# DROIDLESS_VERSION       the release, x.y.z, vx.y.z or x.y.z-<pre-release> (default: the latest)
# DROIDLESS_RELEASE_BASE  where releases live (default https://github.com/fmsouza/droidless/releases);
#                         https:// (curl, or GNU wget) or file:// (cp) only
# DROIDLESS_UNAME_S, DROIDLESS_UNAME_M   stand in for `uname -s` and `uname -m` (tests only)
# It owns <prefix>/bin/droidless, <prefix>/share/droidless/VERSION and
# <prefix>/share/droidless/licenses/ and nothing else: with the default prefix,
# ~/.local/share/droidless/ is also droidless's data directory (the vault, a downloaded SDK), which
# it never touches. The archive is checked against the release's SHA256SUMS before anything is
# replaced, and a failure or a signal before the last step puts the previous files back.
set -eu

main() {
  unset CDPATH
  base="${DROIDLESS_RELEASE_BASE:-https://github.com/fmsouza/droidless/releases}"
  home="${HOME:-}"
  prefix="${DROIDLESS_PREFIX:-}"
  version="${DROIDLESS_VERSION:-}"
  homeprefix=0

  die() {
    printf 'install.sh: %s\n' "$*" >&2
    exit 1
  }
  usage() {
    echo "usage: install.sh [--prefix <dir>]" >&2
    exit 2
  }

  while [ $# -gt 0 ]; do
    case "$1" in
      --prefix)
        [ $# -ge 2 ] || usage
        prefix="$2"
        shift 2
        ;;
      --prefix=*)
        prefix="${1#--prefix=}"
        shift
        ;;
      -h | --help)
        echo "usage: install.sh [--prefix <dir>]"
        echo "environment: DROIDLESS_PREFIX, DROIDLESS_VERSION, DROIDLESS_RELEASE_BASE"
        exit 0
        ;;
      *) usage ;;
    esac
  done
  if [ -z "$prefix" ]; then
    [ -n "$home" ] || die "HOME is unset: set DROIDLESS_PREFIX or pass --prefix"
    prefix="$home/.local"
    homeprefix=1
  fi
  case "$prefix" in /*) ;; *) prefix="$(pwd)/$prefix" ;; esac
  while [ "$prefix" != / ] && [ "${prefix%/}" != "$prefix" ]; do prefix="${prefix%/}"; done

  case "$base" in
    https://* | file://*) ;;
    *) die "the release base must start with https:// or file://, not $base" ;;
  esac
  while [ "${base%/}" != "$base" ]; do base="${base%/}"; done

  version="${version#v}"
  if [ -n "$version" ]; then
    # Checked before it becomes part of a URL and a path; a newline is outside the class too.
    case "$version" in
      *[!0-9A-Za-z.-]*) die "DROIDLESS_VERSION '$version' is not a version: x.y.z, vx.y.z or x.y.z-<pre-release>" ;;
    esac
    printf '%s\n' "$version" | grep -Eq '^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.]+)?$' \
      || die "DROIDLESS_VERSION '$version' is not a version: x.y.z, vx.y.z or x.y.z-<pre-release>"
  fi

  system="${DROIDLESS_UNAME_S:-$(uname -s)}"
  machine="${DROIDLESS_UNAME_M:-$(uname -m)}"
  case "$system" in
    Linux) os=linux ;;
    Darwin)
      os=macos
      # macOS's sudo keeps the person's HOME: root's files would land in it, where an install
      # without sudo could not replace them later.
      if [ "$homeprefix" = 1 ] && [ "$(id -u 2> /dev/null || true)" = 0 ]; then
        # GNU and BusyBox stat take -c; the BSD stat of macOS refuses it and takes -f.
        owner="$(stat -c %u "$home" 2> /dev/null || stat -f %u "$home" 2> /dev/null || true)"
        [ "$owner" = 0 ] || die "this runs as root, and $home is another user's: run it without sudo (it needs none), or set DROIDLESS_PREFIX"
      fi
      # A shell that Rosetta translates says x86_64 on a Mac with Apple silicon.
      if [ "$machine" = x86_64 ] && [ "$(sysctl -n hw.optional.arm64 2> /dev/null || true)" = 1 ]; then
        machine=arm64
      fi
      ;;
    *) die "unsupported system $system: droidless releases are for Linux and macOS (install.ps1 is for Windows)" ;;
  esac
  case "$machine" in
    x86_64 | amd64) arch=x86_64 ;;
    aarch64 | arm64) arch=arm64 ;;
    *) die "unsupported architecture $machine: droidless releases are for x86_64 and arm64" ;;
  esac

  fetcher="cp"
  case "$base" in
    https://*)
      if command -v curl > /dev/null 2>&1; then
        fetcher=curl
      elif command -v wget > /dev/null 2>&1 && LC_ALL=C wget --version 2> /dev/null | grep -q '^GNU Wget [0-9]'; then
        fetcher=wget
      else
        die "an https:// release base needs curl or GNU wget (BusyBox wget cannot be held to https:// and TLS 1.2)"
      fi
      ;;
  esac
  if command -v sha256sum > /dev/null 2>&1; then
    sumtool=sha256sum
  elif command -v shasum > /dev/null 2>&1; then
    sumtool=shasum
  else
    die "needs sha256sum or shasum to verify the download"
  fi

  # fetch <url> <file>
  fetch() {
    case "$fetcher" in
      # https only, redirects included, TLS 1.2 or newer.
      curl) curl -fsSL --proto '=https' --tlsv1.2 -o "$2" "$1" ;;
      # --secure-protocol=TLSv1_2 is a floor on OpenSSL (1.1.0 on) and GnuTLS (3.6.3 on) builds.
      # --https-only guards recursion only, so the redirects of this one download are read from
      # its -S log and checked before the file is used. --no-config (wget 1.17 on) keeps a wgetrc
      # from silencing that log or changing these options; --tries=1 makes one request per hop, as
      # curl does; LC_ALL=C keeps the log untranslated.
      wget)
        fetched=0
        LC_ALL=C wget --no-config --tries=1 --https-only --secure-protocol=TLSv1_2 -S -O "$2" "$1" \
          2> "$tmp/wget.log" || fetched=$?
        hops=0
        hops_are_https "$tmp/wget.log" || hops=$?
        if [ "$hops" = 2 ] && [ "$fetched" != 0 ]; then
          # Failed before any request: nothing came, so there is nothing to vouch for.
          rm -f "$2"
          return 1
        fi
        if [ "$hops" != 0 ]; then
          rm -f "$2"
          die "could not confirm that every request wget made for $1 was https://; nothing was installed"
        fi
        return "$fetched"
        ;;
      cp)
        [ -f "${1#file://}" ] || return 1
        cp "${1#file://}" "$2"
        ;;
    esac
  }
  # Reads wget's log <file>: 0 when it shows a request and every URL wget asked for and every
  # Location it was sent to is https://, 1 when one is not, 2 when it shows no request (a wget
  # that failed before asking, or a log in an unknown shape). A Location without a scheme stays on
  # the scheme of the URL that sent it. The blanks skipped are wget's own (C isspace).
  hops_are_https() {
    LC_ALL=C awk '
      { line = $0; sub(/^[ \t\r\v\f]+/, "", line) }
      tolower(substr(line, 1, 9)) == "location:" {
        url = substr(line, 10); sub(/^[ \t\r\v\f]+/, "", url); sub(/[ \t\r\v\f].*$/, "", url); url = tolower(url)
        if (url ~ /^[a-z][a-z0-9+.-]*:/ && url !~ /^https:\/\//) bad = 1
      }
      line ~ /^--[0-9][0-9-]* [0-9][0-9:]*--[ \t\r\v\f]/ {
        url = line; sub(/^--[0-9][0-9-]* [0-9][0-9:]*--[ \t\r\v\f]+/, "", url)
        # A second try names itself first, as (try: 2) or (try:12).
        sub(/^\(try: *[0-9]+\)[ \t\r\v\f]+/, "", url)
        if (tolower(url) !~ /^https:\/\//) bad = 1
        seen = 1
      }
      END { if (bad) exit 1; if (!seen) exit 2; exit 0 }' "$1"
  }
  # The sha256 of <file>, read from stdin so that no name is escaped in the output.
  sha256_of() {
    if [ "$sumtool" = sha256sum ]; then
      sha256sum < "$1" | awk '{ print $1 }'
    else
      shasum -a 256 < "$1" | awk '{ print $1 }'
    fi
  }
  # Whether <dir> is <prefix>/bin, whatever slashes or links lead to it.
  is_bin() {
    case "$1" in
      '') set -- . ;;
      /*) ;;
      *) set -- "./$1" ;;
    esac
    [ "$(cd "$1" 2> /dev/null && pwd -P)" = "$bin_real" ]
  }

  # The inode, mode, links, owner, group, size and time of <file>, through links, as `ls -L` reads
  # them (POSIX test has no -ef); empty when it cannot be read.
  # shellcheck disable=SC2012 # only the fields before the name are read.
  identity() {
    ls -dLin "$1" 2> /dev/null | awk 'NR == 1 { print $1, $2, $3, $4, $5, $6, $7, $8, $9 }'
  }
  # Whether <file> is the installed binary, a link to it included. Unreadable is not the same.
  is_installed() {
    candidate="$(identity "$1")"
    [ -n "$candidate" ] && [ -n "$installed_id" ] && [ "$candidate" = "$installed_id" ]
  }

  # Each removed only when mktemp returned it, and so only when it is non-empty.
  tmp=""
  stage=""
  newbin=""
  top=""
  swapping=0
  made_prefix=0
  made_bin=0
  made_share=0
  made_data=0
  data="$prefix/share/droidless"
  cleanup() {
    set +e
    trap '' HUP INT TERM
    kept=0
    # Stopped after the swap began and before the binary was renamed into place: what moved in
    # goes back to the stage, then what moved aside goes back. Only mv, and only these two names.
    if [ "$swapping" = 1 ] && [ -e "$newbin" ]; then
      for f in licenses VERSION; do
        if [ ! -e "$stage/$top/share/droidless/$f" ] && [ -e "$data/$f" ]; then
          mv "$data/$f" "$stage/$top/share/droidless/$f" || kept=1
        fi
        if [ -e "$stage/previous/$f" ] || [ -L "$stage/previous/$f" ]; then
          if [ -e "$data/$f" ] || [ -L "$data/$f" ] || ! mv "$stage/previous/$f" "$data/$f"; then kept=1; fi
        fi
      done
    fi
    [ -z "$newbin" ] || rm -f "$newbin"
    [ -z "$tmp" ] || rm -rf "$tmp"
    if [ "$kept" = 1 ]; then
      printf 'install.sh: could not put the previous share/droidless/VERSION and licenses/ back; they are in %s\n' "$stage/previous" >&2
    else
      [ -z "$stage" ] || rm -rf "$stage"
    fi
    # The directories a failed install created, innermost first, each only if it is empty.
    if [ "$swapping" != "done" ]; then
      [ "$made_data" = 0 ] || rmdir "$data" 2> /dev/null
      [ "$made_share" = 0 ] || rmdir "$prefix/share" 2> /dev/null
      [ "$made_bin" = 0 ] || rmdir "$prefix/bin" 2> /dev/null
      [ "$made_prefix" = 0 ] || rmdir "$prefix" 2> /dev/null
    fi
  }
  on_exit() {
    status=$?
    cleanup
    exit "$status"
  }
  trap on_exit EXIT
  trap 'exit 1' HUP INT TERM
  tmp="$(mktemp -d "${TMPDIR:-/tmp}/droidless-install.XXXXXX")"
  [ -n "$tmp" ] || die "mktemp made no directory"

  if [ -n "$version" ]; then
    dl="$base/download/v$version"
    name="droidless-$version-$os-$arch.tar.gz"
    fetch "$dl/SHA256SUMS" "$tmp/SHA256SUMS" || die "could not download $dl/SHA256SUMS"
  else
    dl="$base/latest/download"
    fetch "$dl/SHA256SUMS" "$tmp/SHA256SUMS" || die "could not download $dl/SHA256SUMS"
    name="$(awk -v a="-$os-$arch.tar.gz" '{ n = $2; sub(/^\*/, "", n) }
      n ~ /^droidless-[0-9]/ && length(n) > length(a) && substr(n, length(n) - length(a) + 1) == a { print n; exit }' \
      "$tmp/SHA256SUMS")"
    [ -n "$name" ] || die "the latest release lists no $os $arch archive"
    version="${name#droidless-}"
    version="${version%-"$os"-"$arch".tar.gz}"
    case "$version" in
      *[!0-9A-Za-z.-]*) die "the latest release names $name, whose version is not one" ;;
    esac
    printf '%s\n' "$version" | grep -Eq '^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.]+)?$' \
      || die "the latest release names $name, whose version is not one"
    # Pinned from here on: a release published meanwhile must not mix its files with these sums.
    dl="$base/download/v$version"
    fetch "$dl/SHA256SUMS" "$tmp/SHA256SUMS" || die "could not download $dl/SHA256SUMS"
  fi
  want="$(awk -v n="$name" '$2 == n || $2 == "*" n { print $1; exit }' "$tmp/SHA256SUMS")"
  [ -n "$want" ] || die "SHA256SUMS does not list $name"

  printf 'downloading %s\n' "$name"
  fetch "$dl/$name" "$tmp/$name" || die "could not download $dl/$name"
  got="$(sha256_of "$tmp/$name")"
  [ "$got" = "$want" ] || die "sha256 mismatch for $name (got $got, want $want); nothing was installed"

  [ -e "$prefix" ] || made_prefix=1
  [ -e "$prefix/bin" ] || made_bin=1
  [ -e "$prefix/share" ] || made_share=1
  [ -e "$data" ] || made_data=1
  mkdir -p "$prefix/bin" "$prefix/share" || die "could not create $prefix/bin and $prefix/share"
  # Private, as droidless itself makes its data directory.
  if [ "$made_data" = 1 ]; then
    mkdir -m 700 "$data" || die "could not create $data"
  fi
  # A directory, or a link to one: mv would put the binary inside it.
  [ ! -d "$prefix/bin/droidless" ] || die "$prefix/bin/droidless is a directory"
  stage="$(mktemp -d "$prefix/share/.droidless-install.XXXXXX")"
  [ -n "$stage" ] || die "mktemp made no directory"
  top="droidless-$version-$os-$arch"
  # No path reaches tar: GNU tar reads backslash escapes in the directory of -C (1.35 turns a \n
  # there into a newline), so it unpacks from stdin inside the stage instead.
  (cd "$stage" && tar -xzf -) < "$tmp/$name" || die "could not unpack $name"
  if [ ! -f "$stage/$top/bin/droidless" ] || [ ! -f "$stage/$top/share/droidless/VERSION" ] \
    || [ ! -d "$stage/$top/share/droidless/licenses" ]; then
    die "$name does not hold $top/bin/droidless, share/droidless/VERSION and share/droidless/licenses/"
  fi

  # 1. The new binary beside the old one; nothing is replaced yet. 2. The old VERSION and
  # licenses/ aside, the new ones in. 3. The binary renamed into place. A failure or a signal
  # before 3 ends puts the old ones back (cleanup); the previous ones are removed only after 3.
  newbin="$prefix/bin/.droidless.new.$$"
  if ! { cp "$stage/$top/bin/droidless" "$newbin" && chmod 755 "$newbin"; }; then
    die "could not write $newbin (is $prefix/bin writable, and is the disk full?)"
  fi
  mkdir "$stage/previous" || die "could not create $stage/previous"
  swapping=1
  for f in VERSION licenses; do
    if [ -e "$data/$f" ] || [ -L "$data/$f" ]; then
      mv "$data/$f" "$stage/previous/$f" || die "could not move $data/$f aside"
    fi
    mv "$stage/$top/share/droidless/$f" "$data/$f" || die "could not install $data/$f"
  done
  mv -f "$newbin" "$prefix/bin/droidless" || die "could not install $prefix/bin/droidless"
  swapping="done"

  printf 'droidless %s installed to %s\n' "$version" "$prefix/bin/droidless"

  # Where <prefix>/bin is on PATH, and the first other droidless before it, read as `command -v`
  # would find it, but without running anything.
  bin_real="$(cd "$prefix/bin" && pwd -P)"
  installed_id="$(identity "$prefix/bin/droidless")"
  on_path=0
  other=""
  rest="${PATH:-}:"
  while [ -n "$rest" ]; do
    entry="${rest%%:*}"
    rest="${rest#*:}"
    if is_bin "$entry"; then
      on_path=1
      break
    fi
    while [ "$entry" != / ] && [ "${entry%/}" != "$entry" ]; do entry="${entry%/}"; done
    if [ -z "$other" ] && [ -f "${entry:-.}/droidless" ] && [ -x "${entry:-.}/droidless" ] \
      && ! is_installed "${entry:-.}/droidless"; then
      other="${entry:-.}/droidless"
    fi
  done
  if [ "$on_path" = 0 ]; then
    case "${SHELL:-}" in
      */zsh) profile=.zshrc ;;
      */bash) profile=.bashrc ;;
      *) profile=.profile ;;
    esac
    # A terminal on macOS starts login shells, which read ~/.bash_profile, not ~/.bashrc.
    if [ "$os" = macos ] && [ "$profile" = .bashrc ]; then profile=.bash_profile; fi
    printf '%s is not on PATH in this shell. Run:\n' "$prefix/bin"
    printf '  export PATH="%s:%s"\n' "$prefix/bin" "\$PATH"
    printf 'and add that line to %s.\n' "${home:-~}/$profile"
  fi
  if [ -n "$other" ]; then
    # The dash is U+2014, written as its UTF-8 bytes so that this file stays ASCII.
    printf 'install.sh: warning: %s comes first on your PATH, so "droidless" runs it, not %s \342\200\224 remove it, or put %s before its directory on PATH\n' \
      "$other" "$prefix/bin/droidless" "$prefix/bin" >&2
  fi
  echo "next: droidless --help, or https://github.com/fmsouza/droidless/blob/main/docs/get-started.md"
}

# Everything is defined above and nothing runs until here, so a truncated `curl | sh` runs nothing.
main "$@"
