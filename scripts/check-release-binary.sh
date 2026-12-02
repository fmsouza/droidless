#!/usr/bin/env bash
# Checks a release binary of droidless (M10 D4, D5, D6).
#   scripts/check-release-binary.sh strings <binary>
#   scripts/check-release-binary.sh <linux|macos|windows> <x86_64|arm64> <binary>
# `strings`: the bytes do not hold DROIDLESS_TEST_ENDPOINT, the name only a build with the
# test-endpoint feature can hold, and do hold DROIDLESS_NO_SECRET_STORE, which every build reads,
# so a search that cannot see the binary's strings never passes. The second form runs `strings`
# first, then the system's own checks: on Linux static (no interpreter, no needed library) and of
# the architecture (readelf); on macOS a signature that verifies and the one architecture (codesign,
# lipo); on Windows no import of the Visual C++ runtime or the UCRT (+crt-static).
set -euo pipefail
die() { echo "check-release-binary: $*" >&2; exit 1; }
# A missing tool is named, not mistaken for a bad binary.
need() { command -v "$1" > /dev/null || die "$1 is not installed"; }
usage() {
  echo "usage: scripts/check-release-binary.sh strings <binary> | <linux|macos|windows> <x86_64|arm64> <binary>" >&2
  exit 2
}

# How many lines of <binary> hold any of the patterns, as bytes, whatever the locale. Assign it
# (`n="$(count ...)"`), so a file it cannot read stops the script.
count() {
  local bin="$1" n status=0
  shift
  n="$(LC_ALL=C grep -a -c -F "$@" "$bin")" || status=$?
  [ "$status" -le 1 ] || die "cannot read $bin"
  printf '%s\n' "$n"
}

strings_check() {
  local bin="$1" n
  [ -f "$bin" ] || die "no file $bin"
  n="$(count "$bin" -e DROIDLESS_TEST_ENDPOINT)"
  [ "$n" -eq 0 ] || die "$bin holds DROIDLESS_TEST_ENDPOINT: it was built with the test-endpoint feature"
  n="$(count "$bin" -e DROIDLESS_NO_SECRET_STORE)"
  [ "$n" -gt 0 ] || die "$bin does not hold DROIDLESS_NO_SECRET_STORE, so the search proves nothing"
}

linux_check() {
  local arch="$1" bin="$2" headers dynamic machine needed want
  need readelf
  headers="$(readelf -lW "$bin" 2>/dev/null)" || die "$bin is not an ELF file"
  ! grep -qE '^[[:space:]]*INTERP[[:space:]]' <<< "$headers" || die "$bin is not static: it asks for an interpreter"
  dynamic="$(readelf -dW "$bin" 2>/dev/null)" || die "$bin is not an ELF file"
  needed="$(sed -n 's/.*(NEEDED).*\[\(.*\)\].*/\1/p' <<< "$dynamic" | head -n 1)"
  [ -z "$needed" ] || die "$bin needs $needed"
  machine="$(readelf -hW "$bin" 2>/dev/null | sed -n 's/^[[:space:]]*Machine:[[:space:]]*//p')"
  case "$arch" in
    x86_64) want="Advanced Micro Devices X86-64" ;;
    arm64) want="AArch64" ;;
  esac
  [ "$machine" = "$want" ] || die "$bin is not $arch"
}

macos_check() {
  local arch="$1" bin="$2" archs
  need codesign
  need lipo
  codesign --verify --strict "$bin" 2>/dev/null || die "the signature of $bin does not verify"
  archs="$(lipo -archs "$bin" 2>/dev/null)" || die "$bin is not a Mach-O file"
  archs="$(printf '%s' "$archs" | tr -d '[:space:]')"
  [ "$archs" = "$arch" ] || die "$bin is not $arch"
}

# The architecture is x86_64, the one Windows build (D4).
windows_check() {
  local bin="$2" n
  n="$(count "$bin" -i -e vcruntime140.dll -e api-ms-win-crt-)"
  [ "$n" -eq 0 ] || die "$bin imports VCRUNTIME140.dll or a UCRT library: build with +crt-static"
}

case "${1:-}" in
  strings)
    [ $# -eq 2 ] || usage
    strings_check "$2"
    ;;
  linux | macos | windows)
    [ $# -eq 3 ] || usage
    case "$2" in x86_64 | arm64) ;; *) usage ;; esac
    strings_check "$3"
    "$1_check" "$2" "$3"
    ;;
  *) usage ;;
esac
