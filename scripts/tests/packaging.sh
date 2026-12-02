# shellcheck shell=bash
# Fixtures shared by the packaging tests, sourced after lib.sh (M10 D8).
#   stub_binary          prints the path of a two-line shell script standing in for the binary
#   licences_dir <t>     prints a licences directory like third-party-licenses.py's: README.md and
#                        one file of crate <t>
#   package <os> <arch> <version> <out-dir>   packages the stub; prints the archive's path
#   tamper <src> <dst> add <name> | adddir <name> | version <text> | owner <uid>   a tar.gz copied with one change
scripts_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

stub_binary() {
  local d
  d="$(tmpdir)"
  printf '#!/bin/sh\necho "droidless stub"\n' > "$d/droidless"
  chmod 755 "$d/droidless"
  printf '%s\n' "$d/droidless"
}

licences_dir() {
  local d
  d="$(tmpdir)/licenses"
  mkdir -p "$d/crates/$1"
  printf '# Third-party licences\n' > "$d/README.md"
  printf 'MIT licence text\n' > "$d/crates/$1/LICENSE-MIT"
  printf '%s\n' "$d"
}

package() {
  local os="$1" arch="$2" version="$3" dest="$4"
  "$scripts_dir/package-release.sh" "$os" "$arch" "$version" "$(stub_binary)" "$(licences_dir "t-$os-$arch")" "$dest"
}

tamper() {
  python3 -I - "$@" <<'PY'
import io, sys, tarfile
src, dst, what, arg = sys.argv[1:5]
with tarfile.open(src) as a, tarfile.open(dst, "w:gz") as b:
    top = a.getnames()[0].split("/")[0]
    for m in a.getmembers():
        data = a.extractfile(m).read() if m.isfile() else None
        if what == "version" and m.name.endswith("share/droidless/VERSION"):
            data = arg.encode()
            m.size = len(data)
        if what == "owner" and m.name.endswith("bin/droidless"):
            m.uid = int(arg)
        b.addfile(m, io.BytesIO(data) if data is not None else None)
    if what == "adddir":
        info = tarfile.TarInfo(top + "/" + arg)
        info.type = tarfile.DIRTYPE
        info.mode = 0o755
        b.addfile(info)
    if what == "add":
        info = tarfile.TarInfo(top + "/" + arg)
        info.size = 2
        b.addfile(info, io.BytesIO(b"x\n"))
PY
}
