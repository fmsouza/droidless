"""Tests of scripts/third-party-licenses.py (M10 D7), on fixture `cargo metadata` documents."""

import hashlib
import json
import pathlib
import shutil
import subprocess
import sys
import tempfile
import unittest

HERE = pathlib.Path(__file__).resolve().parent
ROOT = HERE.parent.parent
SCRIPT = ROOT / "scripts" / "third-party-licenses.py"
FIXTURES = HERE / "fixtures" / "licenses"
MUSL = "x86_64-unknown-linux-musl"
WINDOWS = "x86_64-pc-windows-msvc"


def sha256(data):
    return hashlib.sha256(data).hexdigest()


class ThirdPartyLicensesTest(unittest.TestCase):
    def setUp(self):
        holder = tempfile.TemporaryDirectory()
        self.addCleanup(holder.cleanup)
        self.tmp = pathlib.Path(holder.name)
        self.out = self.tmp / "notices"
        self.vendored = self.tmp / "vendored"
        self.vendored.mkdir()
        self.rows = []
        # Stand-ins for the Rust and musl files the real vendored directory holds.
        self.vendor("rust-LICENSE-MIT.txt", "rust", "1.100.1", b"rust mit\n")
        self.vendor("rust-LICENSE-APACHE.txt", "rust", "1.100.1", b"rust apache\n")
        self.vendor("rust-COPYRIGHT.txt", "rust", "1.100.1", b"rust copyright\n")
        self.vendor("musl-COPYRIGHT.txt", "musl", "1.2.5", b"musl copyright\n")

    def vendor(self, name, component, version, content, sha=None):
        (self.vendored / name).write_bytes(content)
        self.rows.append(
            "\t".join([name, component, version, "https://example.invalid/" + name, sha or sha256(content)])
        )
        self.write_sources()

    def write_sources(self):
        header = "file\tcomponent\tversion\turl\tsha256"
        (self.vendored / "SOURCES.tsv").write_text("\n".join([header] + self.rows) + "\n")

    def run_script(self, target, metadata="metadata.json", metadata_path=None):
        path = metadata_path or FIXTURES / metadata
        return subprocess.run(
            [
                sys.executable, "-I", str(SCRIPT), "--target", target,
                "--metadata", str(path), "--vendored", str(self.vendored), str(self.out),
            ],
            capture_output=True,
            text=True,
            check=False,
        )

    def test_writes_each_crates_licence_files_when_the_metadata_lists_them(self):
        # Arrange
        pkg = FIXTURES / "pkgs" / "alpha-1.0.0"
        # Act
        result = self.run_script(WINDOWS)
        # Assert
        self.assertEqual(result.returncode, 0, result.stderr)
        for name in ("LICENSE-MIT", "LICENSE-APACHE"):
            self.assertEqual((self.out / "alpha-1.0.0" / name).read_bytes(), (pkg / name).read_bytes())
        self.assertFalse((self.out / "alpha-1.0.0" / "README.md").exists())
        self.assertTrue((self.out / "beta-0.5.0" / "NOTICE").is_file())
        self.assertTrue((self.out / "beta-0.5.0" / "copying.txt").is_file())

    def test_follows_only_normal_dependencies_when_walking_from_droidless_cli(self):
        # Act
        result = self.run_script(WINDOWS)
        # Assert
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertFalse((self.out / "cc-1.0.0").exists())
        self.assertFalse((self.out / "assert_cmd-2.0.0").exists())

    def test_skips_workspace_members_when_walking(self):
        # Act
        result = self.run_script(WINDOWS)
        # Assert
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertFalse((self.out / "droidless-core-0.0.0").exists())
        self.assertFalse((self.out / "droidless-cli-0.0.0").exists())

    def test_uses_the_vendored_file_when_a_crate_ships_none(self):
        # Arrange
        self.vendor("gamma-LICENSE-APACHE.txt", "gamma", "2.0.0", b"vendored gamma\n")
        # Act
        result = self.run_script(WINDOWS, "metadata-unlicensed.json")
        # Assert
        self.assertEqual(result.returncode, 0, result.stderr)
        copied = self.out / "gamma-2.0.0" / "gamma-LICENSE-APACHE.txt"
        self.assertEqual(copied.read_bytes(), b"vendored gamma\n")

    def test_fails_naming_the_crate_when_it_ships_no_licence_and_none_is_vendored(self):
        # Act
        result = self.run_script(WINDOWS, "metadata-unlicensed.json")
        # Assert
        self.assertEqual(result.returncode, 1)
        self.assertEqual(
            result.stderr,
            "third-party-licenses: gamma 2.0.0 ships no licence file \u2014 copy its licence into "
            "licenses/vendored/ and add its line to SOURCES.tsv\n",
        )

    def test_fails_when_a_vendored_file_does_not_match_its_sha256(self):
        # Arrange
        want = "0" * 64
        self.vendor("gamma-LICENSE-APACHE.txt", "gamma", "2.0.0", b"vendored gamma\n", sha=want)
        got = sha256(b"vendored gamma\n")
        # Act
        result = self.run_script(WINDOWS, "metadata-unlicensed.json")
        # Assert
        self.assertEqual(result.returncode, 1)
        self.assertEqual(
            result.stderr,
            f"third-party-licenses: licenses/vendored/gamma-LICENSE-APACHE.txt does not match "
            f"SOURCES.tsv (got {got}, want {want})\n",
        )

    def test_fails_and_writes_nothing_when_the_out_dir_holds_an_earlier_run(self):
        # Arrange
        stale = self.out / "gone-0.1.0"
        stale.mkdir(parents=True)
        (stale / "LICENSE").write_bytes(b"stale\n")
        # Act
        result = self.run_script(WINDOWS)
        # Assert
        self.assertEqual(result.returncode, 1)
        self.assertEqual(
            result.stderr,
            f"third-party-licenses: {self.out} is not empty \u2014 remove it, or name a new directory\n",
        )
        self.assertEqual(sorted(p.name for p in self.out.iterdir()), ["gone-0.1.0"])

    def test_fails_when_the_metadata_has_no_droidless_cli(self):
        # Arrange
        path = self.tmp / "no-cli.json"
        path.write_text(json.dumps({"packages": [], "workspace_members": [], "resolve": {"nodes": []}}))
        # Act
        result = self.run_script(WINDOWS, metadata_path=path)
        # Assert
        self.assertEqual(result.returncode, 1)
        self.assertEqual(result.stderr, "third-party-licenses: no package droidless-cli in the metadata\n")

    def test_adds_the_proto_notice_and_the_gradle_shell_when_any_target_is_given(self):
        # Act
        result = self.run_script(WINDOWS)
        # Assert
        self.assertEqual(result.returncode, 0, result.stderr)
        apache = (ROOT / "LICENSE-APACHE").read_bytes()
        for directory in ("droidless-artifact-proto", "gradle-wrapper"):
            self.assertEqual((self.out / directory / "LICENSE-APACHE").read_bytes(), apache)
            self.assertTrue((self.out / directory / "SOURCES.txt").is_file())
        self.assertTrue((self.out / "droidless-artifact-proto" / "NOTICE").is_file())
        self.assertEqual((self.out / "rust" / "LICENSE-MIT").read_bytes(), b"rust mit\n")
        self.assertEqual((self.out / "rust" / "COPYRIGHT").read_bytes(), b"rust copyright\n")

    def test_adds_musl_only_when_the_target_is_linux_musl(self):
        # Act
        windows = self.run_script(WINDOWS)
        windows_has_musl = (self.out / "musl").exists()
        shutil.rmtree(self.out)
        linux = self.run_script(MUSL)
        # Assert
        self.assertEqual(windows.returncode, 0, windows.stderr)
        self.assertEqual(linux.returncode, 0, linux.stderr)
        self.assertFalse(windows_has_musl)
        self.assertEqual((self.out / "musl" / "COPYRIGHT").read_bytes(), b"musl copyright\n")

    def test_index_lists_every_component_when_a_crate_is_vendored(self):
        # Arrange
        self.vendor("gamma-LICENSE-APACHE.txt", "gamma", "2.0.0", b"vendored gamma\n")
        # Act
        result = self.run_script(MUSL, "metadata-unlicensed.json")
        # Assert
        self.assertEqual(result.returncode, 0, result.stderr)
        lines = (self.out / "README.md").read_text().splitlines()
        self.assertEqual(lines[1], "")
        self.assertEqual(lines[2], "| Component | Version | Licence | Files |")
        rows = [line for line in lines if line.startswith("| ") and "---" not in line][1:]
        names = [row.split("|")[1].strip() for row in rows]
        self.assertEqual(
            names,
            ["alpha", "beta", "droidless-artifact-proto", "gamma", "gradle-wrapper", "musl", "rust"],
        )
        self.assertIn("| gamma | 2.0.0 | Apache-2.0 OR MIT | gamma-2.0.0/gamma-LICENSE-APACHE.txt |", lines)
        self.assertEqual(len(lines[0].splitlines()), 1)


if __name__ == "__main__":
    unittest.main()
