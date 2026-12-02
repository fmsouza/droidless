#!/usr/bin/env python3
"""Collects the third-party licence notices of one release target (M10 D7).

    python3 -I scripts/third-party-licenses.py --target <triple> [--metadata <file>] <out-dir>

Writes <out-dir>/<crate>-<version>/<file> for every crate droidless-cli ships on the target,
rust/, droidless-artifact-proto/, gradle-wrapper/, musl/ (a linux-musl target) and README.md.
<out-dir> must be empty or absent, so no earlier run's notice stays in it.
--metadata replaces running `cargo metadata` (tests); --vendored replaces licenses/vendored.
"""

import argparse
import hashlib
import json
import pathlib
import re
import shutil
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
LICENCE_FILE = re.compile(r"^(licen[cs]e|copying|notice|copyright)", re.IGNORECASE)
APACHE = "Apache-2.0"


class Failure(Exception):
    """A failure the script reports as one line and exit 1."""


def load_metadata(target, path):
    if path:
        text = pathlib.Path(path).read_text(encoding="utf-8")
        base = pathlib.Path(path).resolve().parent
    else:
        command = ["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", target]
        try:
            done = subprocess.run(command, cwd=ROOT, capture_output=True, text=True, check=False)
        except OSError as error:
            raise Failure(f"cannot run cargo metadata: {error}")
        if done.returncode != 0:
            raise Failure("cargo metadata failed: " + done.stderr.strip().replace("\n", " "))
        text, base = done.stdout, ROOT
    return json.loads(text), base


def shipped_crates(metadata):
    """The non-workspace packages reachable from droidless-cli through normal dependencies."""
    packages = {p["id"]: p for p in metadata["packages"]}
    members = set(metadata["workspace_members"])
    start = next((i for i, p in packages.items() if p["name"] == "droidless-cli" and i in members), None)
    if start is None:
        raise Failure("no package droidless-cli in the metadata")
    nodes = {n["id"]: n for n in metadata["resolve"]["nodes"]}
    seen, stack = {start}, [start]
    while stack:
        for dep in nodes.get(stack.pop(), {}).get("deps", []):
            if not any(kind["kind"] is None for kind in dep["dep_kinds"]):
                continue
            if dep["pkg"] not in seen:
                seen.add(dep["pkg"])
                stack.append(dep["pkg"])
    shipped = [packages[i] for i in seen if i not in members]
    return sorted(shipped, key=lambda p: (p["name"], p["version"]))


def read_sources(vendored):
    rows = {}
    text = (vendored / "SOURCES.tsv").read_text(encoding="utf-8")
    for line in text.splitlines()[1:]:
        if line.strip():
            file, component, version, url, sha = line.split("\t")
            rows.setdefault((component, version), []).append((file, sha))
    return rows


def vendored_file(vendored, name, sha):
    data = (vendored / name).read_bytes()
    got = hashlib.sha256(data).hexdigest()
    if got != sha:
        raise Failure(f"licenses/vendored/{name} does not match SOURCES.tsv (got {got}, want {sha})")
    return data


def copy_vendored(rows, vendored, component, version, directory, rename=None):
    """Copies a component's vendored files into directory; returns the file names written."""
    entries = rows.get((component, version), [])
    if not entries:
        raise Failure(f"licenses/vendored/ has no {component} {version} line in SOURCES.tsv")
    directory.mkdir(parents=True, exist_ok=True)
    names = []
    for name, sha in entries:
        data = vendored_file(vendored, name, sha)
        written = rename(name) if rename else name
        (directory / written).write_bytes(data)
        names.append(written)
    return sorted(names)


def drop_prefix(prefix):
    def rename(name):
        name = name[len(prefix):] if name.startswith(prefix) else name
        return name[: -len(".txt")] if name.endswith(".txt") else name

    return rename


def component_version(rows, component):
    versions = sorted(v for c, v in rows if c == component)
    if not versions:
        raise Failure(f"licenses/vendored/ has no {component} line in SOURCES.tsv")
    return versions[-1]


def collect(target, metadata_path, vendored, out):
    # An earlier run's notices would stay beside this one's, and the archive's check accepts them.
    if out.is_dir() and any(out.iterdir()):
        raise Failure(f"{out} is not empty \u2014 remove it, or name a new directory")
    metadata, base = load_metadata(target, metadata_path)
    crates = shipped_crates(metadata)
    rows = read_sources(vendored)
    index = []  # (name, version, licence, [files relative to out])
    for crate in crates:
        name, version = crate["name"], crate["version"]
        directory = out / f"{name}-{version}"
        package = (base / crate["manifest_path"]).parent
        found = sorted(f for f in package.iterdir() if f.is_file() and LICENCE_FILE.match(f.name))
        if found:
            directory.mkdir(parents=True, exist_ok=True)
            names = []
            for source in found:
                shutil.copyfile(source, directory / source.name)
                names.append(source.name)
        elif (name, version) in rows:
            names = copy_vendored(rows, vendored, name, version, directory)
        else:
            raise Failure(
                f"{name} {version} ships no licence file \u2014 copy its licence into "
                "licenses/vendored/ and add its line to SOURCES.tsv"
            )
        index.append((name, version, crate.get("license") or "unknown",
                      [f"{directory.name}/{n}" for n in sorted(names)]))

    rust = component_version(rows, "rust")
    names = copy_vendored(rows, vendored, "rust", rust, out / "rust", drop_prefix("rust-"))
    index.append(("rust", rust, "MIT OR Apache-2.0", [f"rust/{n}" for n in names]))

    if target.endswith("-linux-musl"):
        musl = component_version(rows, "musl")
        names = copy_vendored(rows, vendored, "musl", musl, out / "musl", drop_prefix("musl-"))
        index.append(("musl", musl, "MIT", [f"musl/{n}" for n in names]))

    apache = (ROOT / "LICENSE-APACHE").read_bytes()
    protos = ROOT / "crates" / "droidless-artifact" / "proto"
    shell = ROOT / "crates" / "droidless-build" / "shell"
    for directory, sources, version in (
        ("droidless-artifact-proto", [protos / "NOTICE", protos / "SOURCES.txt"], "-"),
        ("gradle-wrapper", [shell / "SOURCES.txt"], gradle_version(shell / "SOURCES.txt")),
    ):
        (out / directory).mkdir(parents=True, exist_ok=True)
        for source in sources:
            shutil.copyfile(source, out / directory / source.name)
        (out / directory / "LICENSE-APACHE").write_bytes(apache)
        files = sorted([s.name for s in sources] + ["LICENSE-APACHE"])
        index.append((directory, version, APACHE, [f"{directory}/{n}" for n in files]))

    write_index(out, index)


def gradle_version(sources):
    match = re.search(r"Gradle (\d+\.\d+\.\d+)", sources.read_text(encoding="utf-8"))
    return match.group(1) if match else "-"


def write_index(out, index):
    lines = [
        "The third-party software in this droidless release and its licences; each licence file is in the listed path.",
        "",
        "| Component | Version | Licence | Files |",
        "|---|---|---|---|",
    ]
    for name, version, licence, files in sorted(index, key=lambda r: (r[0].lower(), r[1])):
        lines.append(f"| {name} | {version} | {licence} | {', '.join(files)} |")
    (out / "README.md").write_text("\n".join(lines) + "\n", encoding="utf-8", newline="\n")


def main():
    parser = argparse.ArgumentParser(prog="third-party-licenses.py")
    parser.add_argument("--target", required=True)
    parser.add_argument("--metadata")
    parser.add_argument("--vendored", default=str(ROOT / "licenses" / "vendored"))
    parser.add_argument("out_dir")
    args = parser.parse_args()
    try:
        collect(args.target, args.metadata, pathlib.Path(args.vendored), pathlib.Path(args.out_dir))
    except Failure as failure:
        print(f"third-party-licenses: {failure}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
