#!/usr/bin/env bash
# Packages a built droidless into its release archive, or checks one (M10 D8, pre-flight 26).
#   scripts/package-release.sh <os> <arch> <version> <binary> <licences-dir> <out-dir>
#   scripts/package-release.sh --check <os> <arch> <version> <archive>
# <os>-<arch> is linux-x86_64, linux-arm64, macos-x86_64, macos-arm64 or windows-x86_64. Writes
# <out-dir>/droidless-<version>-<os>-<arch>.tar.gz (.zip on Windows), whose one top directory of the
# same name holds bin/droidless (bin/droidless.exe), LICENSE-MIT, LICENSE-APACHE, README.md,
# share/droidless/VERSION and share/droidless/licenses/ (the contents of <licences-dir>, whose
# README.md indexes it); checks it as `--check` does, and prints its path. `--check` refuses an
# archive that holds anything else outside share/droidless/licenses/, lacks any of those files, has
# a VERSION that is not "<version>" and a newline, and, in a tarball, a binary that is not mode 755
# or an entry not owned by 0:0 (read with python3's tarfile, since GNU tar and bsdtar print them
# differently). Tarballs have names sorted and no macOS metadata; the zip is written by
# `python3 -I -m zipfile -c`, because the Windows runner's bash has no `zip`.
set -euo pipefail
die() { echo "package-release: $*" >&2; exit 1; }
usage() {
  echo "usage: scripts/package-release.sh <os> <arch> <version> <binary> <licences-dir> <out-dir>" >&2
  echo "       scripts/package-release.sh --check <os> <arch> <version> <archive>" >&2
  exit 2
}

# Exits 2 unless <os> <arch> <version> name a release archive; sets `name` and `exe`.
validate() {
  local os="$1" arch="$2" version="$3"
  case "$os-$arch" in
    linux-x86_64 | linux-arm64 | macos-x86_64 | macos-arm64 | windows-x86_64) ;;
    *)
      echo "package-release: $os-$arch is not a release platform" >&2
      exit 2
      ;;
  esac
  if [[ ! "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.]+)?$ ]]; then
    echo "package-release: '$version' is not a version: x.y.z or x.y.z-<pre-release>" >&2
    exit 2
  fi
  name="droidless-$version-$os-$arch"
  exe=""
  if [ "$os" = windows ]; then exe=.exe; fi
}

# What python3 prints here goes to sys.stdout.buffer, as bytes: on Windows its text stdout writes
# each "\n" as "\r\n", which a `read` or a comparison would keep.

# <kind>\t<name>\t<uid>\t<gid>\t<mode> of every entry of <archive>, a tarball or a zip whose
# owners and modes are not read (0, 0, 0): <kind> is `d`, `f`, or `other` for any other kind; a name
# outside <top>/ is `outside`, and <top> itself is `.`.
entries() {
  python3 -I - "$1" "$2" <<'PY'
import sys, tarfile, zipfile
archive, top = sys.argv[1:3]
rows = []
if archive.endswith(".zip"):
    with zipfile.ZipFile(archive) as z:
        for i in z.infolist():
            name = i.filename.rstrip("/")
            rows.append(("d" if i.is_dir() else "f", name, 0, 0, 0))
else:
    with tarfile.open(archive) as t:
        for m in t.getmembers():
            kind = "d" if m.isdir() else "f" if m.isfile() else "other"
            rows.append((kind, m.name, m.uid, m.gid, m.mode & 0o7777))
for kind, name, uid, gid, mode in rows:
    if name == top:
        rel = "."
    elif name.startswith(top + "/"):
        rel = name[len(top) + 1:]
    else:
        kind, rel = "outside", name
    sys.stdout.buffer.write(("\t".join([kind, rel, str(uid), str(gid), "%o" % mode]) + "\n").encode("utf-8"))
PY
}

# The bytes of <member> in <archive>, which holds <top>/<member>.
member_bytes() {
  python3 -I - "$1" "$2" <<'PY'
import sys, tarfile, zipfile
archive, member = sys.argv[1:3]
if archive.endswith(".zip"):
    with zipfile.ZipFile(archive) as z:
        sys.stdout.buffer.write(z.read(member))
else:
    with tarfile.open(archive) as t:
        sys.stdout.buffer.write(t.extractfile(member).read())
PY
}

check() {
  local os="$1" arch="$2" version="$3" archive="$4" work kind rel uid gid mode problems=""
  validate "$os" "$arch" "$version"
  [ -f "$archive" ] || die "no archive $archive"
  work="$(mktemp -d)"
  # shellcheck disable=SC2064 # work is fixed now.
  trap "rm -rf '$work'" RETURN
  entries "$archive" "$name" > "$work/entries" || die "cannot read $archive"
  : > "$work/files"
  while IFS=$'\t' read -r kind rel uid gid mode; do
    case "$kind" in
      outside) problems="$problems
  outside $name/: $rel" ;;
      other) problems="$problems
  not a file or directory: $rel" ;;
      f) printf '%s\n' "$rel" >> "$work/files" ;;
      d)
        case "$rel" in
          . | bin | share | share/droidless | share/droidless/licenses | share/droidless/licenses/*) ;;
          *) problems="$problems
  unexpected directory: $rel" ;;
        esac
        ;;
    esac
    if [ "$os" != windows ] && { [ "$uid" != 0 ] || [ "$gid" != 0 ]; }; then
      problems="$problems
  $rel is owned by $uid:$gid, not 0:0"
    fi
    if [ "$os" != windows ] && [ "$rel" = "bin/droidless" ] && [ "$mode" != 755 ]; then
      problems="$problems
  bin/droidless is mode $mode, not 755"
    fi
  done < "$work/entries"
  # What varies per target (D7) is under share/droidless/licenses/; its README.md is not.
  awk '$0 != "share/droidless/licenses/README.md" && index($0, "share/droidless/licenses/") == 1 { next } { print }' \
    "$work/files" | sort > "$work/fixed"
  printf '%s\n' "bin/droidless$exe" LICENSE-MIT LICENSE-APACHE README.md share/droidless/VERSION \
    share/droidless/licenses/README.md | sort > "$work/want"
  while IFS= read -r rel; do
    problems="$problems
  unexpected: $rel"
  done < <(comm -13 "$work/want" "$work/fixed")
  while IFS= read -r rel; do
    problems="$problems
  missing: $rel"
  done < <(comm -23 "$work/want" "$work/fixed")
  # Not a pipe into grep -q: under pipefail, comm could die of SIGPIPE once grep has its match (SC2337).
  if grep -qx 'share/droidless/VERSION' < <(comm -12 "$work/want" "$work/fixed"); then
    if [ "$(member_bytes "$archive" "$name/share/droidless/VERSION"; echo x)" != "$version"$'\n'"x" ]; then
      problems="$problems
  share/droidless/VERSION is not \"$version\" and a newline"
    fi
  fi
  [ -z "$problems" ] || die "$archive is not droidless $version for $os-$arch:$problems"
}

if [ "${1:-}" = --check ]; then
  [ $# -eq 5 ] || usage
  check "$2" "$3" "$4" "$5"
  exit 0
fi

[ $# -eq 6 ] || usage
os="$1" arch="$2" version="$3" binary="$4" licences="$5"
validate "$os" "$arch" "$version"
[ -f "$binary" ] || die "no binary at $binary"
[ -f "$licences/README.md" ] || die "$licences holds no README.md: not the licences directory of third-party-licenses.py"
root="$(cd "$(dirname "$0")/.." && pwd)"
mkdir -p "$6"
dest="$(cd "$6" && pwd)"

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
stage="$work/$name"
share="$stage/share/droidless"
mkdir -p "$stage/bin" "$share"
install -m 755 -- "$binary" "$stage/bin/droidless$exe"
for f in LICENSE-MIT LICENSE-APACHE README.md; do
  [ -f "$root/$f" ] || die "no $root/$f"
  cp "$root/$f" "$stage/$f"
done
printf '%s\n' "$version" > "$share/VERSION"
cp -R -- "$licences" "$share/licenses"
# Whatever the umask here, and the modes of what was copied.
chmod -R u=rwX,go=rX "$stage"

if [ "$os" = windows ]; then
  archive="$name.zip"
  (cd "$work" && python3 -I -m zipfile -c "$archive" "$name")
else
  archive="$name.tar.gz"
  # Read whole first: under pipefail, a pipe into grep -q could take the wrong branch (SC2337).
  tar_version="$(tar --version 2> /dev/null || true)"
  if grep -qi 'gnu tar' <<< "$tar_version"; then
    tar_opts=(--owner=0 --group=0 --numeric-owner --sort=name "$name")
  else
    # bsdtar has no --sort: the names go in GNU tar's order, and nothing is recursed into.
    (cd "$work" && find "$name" | tr / '\001' | LC_ALL=C sort | tr '\001' /) > "$work/names"
    tar_opts=(--uid 0 --gid 0 --numeric-owner --no-mac-metadata --no-xattrs --no-acls --no-fflags -n -T "$work/names")
  fi
  # No -C: GNU tar reads backslash escapes in its directory, which a TMPDIR may hold.
  (cd "$work" && COPYFILE_DISABLE=1 tar -czf "$archive" "${tar_opts[@]}")
fi
check "$os" "$arch" "$version" "$work/$archive"
# To its own name only once it is checked, and whole.
cp -- "$work/$archive" "$dest/$archive.tmp"
mv -- "$dest/$archive.tmp" "$dest/$archive"
echo "$dest/$archive"
