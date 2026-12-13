"""Exercise the Linux tool setup with synthetic archives and no network."""

import hashlib
import io
import os
import shutil
import subprocess
import sys
import tarfile
import tempfile
import unittest
from pathlib import Path

import tomllib

SCRIPTS = Path(__file__).resolve().parent
CATALOG = SCRIPTS / "ci_releases.toml"
LAUNCH = """import sys
sys.path.insert(0, ".")
import ci_releases
ci_releases.main("Linux", "x86_64")
"""


def digest(data):
    return hashlib.sha256(data).hexdigest()


def archive(key, data, kind=tarfile.REGTYPE):
    out = io.BytesIO()
    with tarfile.open(fileobj=out, mode="w:gz") as tar:
        info = tarfile.TarInfo(key)
        info.type = kind
        info.size = len(data)
        tar.addfile(info, io.BytesIO(data))
    return out.getvalue()


class Releases(unittest.TestCase):
    def setUp(self):
        work = tempfile.TemporaryDirectory()
        self.addCleanup(work.cleanup)
        self.root = Path(work.name)
        self.cache = self.root / "archives"
        self.cache.mkdir()
        self.tools = self.root / ".harness/tools"
        self.pins = self.root / "harness/tools.toml"
        self.pins.parent.mkdir()
        for name in ("bounded_output.py", "ci_tools.py", "ci_releases.py"):
            shutil.copyfile(SCRIPTS / name, self.root / name)
        self.catalog = tomllib.loads(CATALOG.read_text())
        self.curl = self.root / "curl"
        self.curl.write_text(
            "#!"
            + sys.executable
            + "\n"
            + """import os,sys
from pathlib import Path
args = sys.argv[1:]
Path("requested").touch()
assert args[0] == "-q" and "INTERNAL" not in os.environ
assert args[args.index("--proto-redir") + 1] == "=https"
assert args[args.index("--proto") + 1] == "=https"
assert args[args.index("--max-time") + 1] == "15"
url = args[-1]
assert url.startswith("https://github.com/")
if "cargo-nextest" in url:
    sys.exit(28)
sys.stdout.buffer.write((Path("archives") / url.split("/")[-1]).read_bytes())
"""
        )
        self.curl.chmod(0o755)
        self.files = {}
        self.data = b"#!/bin/sh\n: > executed\n"
        for key, row in self.catalog.items():
            package = row["x86_64"]
            file = self.cache / package["file"]
            file.write_bytes(archive(package["member"], self.data))
            self.files[key] = file
            package.update(archive=digest(file.read_bytes()), binary=digest(self.data))
        lines = []
        for key, row in self.catalog.items():
            lines.extend(
                [
                    f"[tool.{key}]",
                    f'version = "{row["version"]}"',
                    f'source = "{row["source"]}"',
                    f'sha256 = "{digest(self.data)}"',
                ]
            )
            if key == "cargo-llvm-cov":
                lines.append('version_args = ["llvm-cov", "--version"]')
        self.pins.write_text("\n".join(lines))

    def restore(self, scheduled=False, *, download=False, error=None):
        text = CATALOG.read_text()
        for key, row in tomllib.loads(text).items():
            for field in ("archive", "binary"):
                text = text.replace(
                    row["x86_64"][field], self.catalog[key]["x86_64"][field]
                )
        (self.root / CATALOG.name).write_text(text)
        flags = ["--download"] if download else ["--archives", str(self.cache)]
        result = subprocess.run(
            [sys.executable, "-I", "-B", "-c", LAUNCH, *flags],
            cwd=self.root,
            env={
                "PATH": str(self.root),
                "INTERNAL": "private",
                "GITHUB_JOB": "scheduled" if scheduled else "fast",
            },
            check=False,
            text=True,
            capture_output=True,
            timeout=20,
        )
        self.assertEqual(result.returncode, 1 if error else 0, result.stderr)
        if error:
            self.assertIn(error, result.stderr)
            self.assertIn("help:", result.stderr)
        self.assertFalse((self.root / "executed").exists())
        self.output = result.stdout
        return {p.name for p in (self.tools / "bin").glob("*")}

    def test_only_verified_release_files_get_installer_records(self):
        self.assertEqual(
            self.restore(), {"cargo-deny", "cargo-nextest", "cargo-llvm-cov"}
        )
        for key in ("cargo-deny", "cargo-nextest", "cargo-llvm-cov"):
            binary = self.tools / "bin" / key
            self.assertEqual(binary.read_bytes(), self.data)
            self.assertTrue(os.access(binary, os.X_OK))
            self.assertEqual(
                (self.tools / "sha256" / key).read_text(), digest(self.data) + "\n"
            )

    def test_corruption_and_forged_sidecar_affect_only_one_tool(self):
        file = self.files["cargo-deny"]
        file.write_bytes(b"replacement")
        file.with_suffix(".sha256").write_text(digest(file.read_bytes()))
        self.assertEqual(
            self.restore(True), {"cargo-llvm-cov", "cargo-nextest", "lychee"}
        )
        self.assertFalse((self.tools / "sha256/cargo-deny").exists())

    def test_wrong_binary_hash_linked_member_and_linked_archive(self):
        package = self.catalog["cargo-deny"]["x86_64"]
        wrong = archive(package["member"], b"replacement")
        self.files["cargo-deny"].write_bytes(wrong)
        package["archive"] = digest(wrong)
        file = self.files["cargo-nextest"]
        file.write_bytes(archive("cargo-nextest", self.data, tarfile.SYMTYPE))
        self.catalog["cargo-nextest"]["x86_64"]["archive"] = digest(file.read_bytes())
        file = self.files["cargo-llvm-cov"]
        file.symlink_to(file.rename(self.root / "other"))
        self.assertEqual(self.restore(), set())
        self.assertFalse(self.tools.exists())

    def test_changed_pin_source_and_probe_never_download(self):
        self.pins.write_text(
            self.pins.read_text()
            .replace("0.21.0", "0.21.1")
            .replace("nextest-rs", "other")
            .replace('llvm-cov", "--version', 'llvm-cov", "--help')
        )
        self.assertEqual(self.restore(download=True), set())
        self.assertFalse((self.root / "requested").exists())
        self.assertFalse(self.tools.exists())

    def test_scheduled_job_enables_lychee(self):
        self.assertEqual(
            self.restore(True),
            {"cargo-llvm-cov", "cargo-nextest", "cargo-deny", "lychee"},
        )

    def test_invalid_pins_stop_before_any_download(self):
        self.pins.write_text('tool = "bad"')
        self.restore(download=True, error="release-pins")
        self.assertFalse((self.root / "requested").exists())
        self.assertFalse(self.tools.exists())

    def test_linked_state_never_receives_tools(self):
        self.tools.parent.symlink_to(self.cache)
        self.restore(error="release-state")
        self.assertFalse((self.cache / "tools").exists())

    def test_missing_project_hash_never_downloads(self):
        self.pins.write_text(
            self.pins.read_text().replace(f'sha256 = "{digest(self.data)}"', "")
        )
        self.assertEqual(self.restore(download=True), set())
        self.assertFalse((self.root / "requested").exists())
        self.assertFalse(self.tools.exists())

    def test_explicit_download_pin_never_uses_the_release(self):
        self.pins.write_text(
            self.pins.read_text().replace(digest(self.data), "a" * 64, 1)
        )
        self.assertEqual(self.restore(), {"cargo-llvm-cov", "cargo-nextest"})

    def test_archive_limit_and_missing_file_are_local_misses(self):
        self.files["cargo-deny"].unlink()
        with self.files["cargo-llvm-cov"].open("wb") as file:
            file.truncate(16 * 1024 * 1024 + 1)
        self.assertEqual(self.restore(), {"cargo-nextest"})

    def test_miss_names_the_failed_hash_without_printing_the_path(self):
        self.files["cargo-deny"].write_bytes(b"bad")
        package = self.catalog["cargo-nextest"]["x86_64"]
        wrong = archive(package["member"], b"replacement")
        self.files["cargo-nextest"].write_bytes(wrong)
        package["archive"] = digest(wrong)
        self.restore()
        self.assertIn("cargo-deny release miss (archive digest)", self.output)
        self.assertIn("cargo-nextest release miss (executable digest)", self.output)
        self.assertNotIn(str(self.cache), self.output)

    def test_existing_state_is_untouched(self):
        self.tools.mkdir(parents=True)
        self.restore(error="release-state")
        self.assertEqual(list(self.tools.iterdir()), [])

    def test_timeout_keeps_the_other_tools(self):
        self.assertEqual(self.restore(download=True), {"cargo-deny", "cargo-llvm-cov"})
        self.assertIn("cargo-nextest release miss", self.output)

    def test_catalog_matches_the_shipped_pins(self):
        pins = {}
        for pack in ("core", "rust"):
            path = SCRIPTS.parent / "packs" / pack / "pack.toml"
            for row in tomllib.loads(path.read_text())["tools"]:
                pins[row["name"]] = (row["version"], row["source"])
        self.assertEqual(
            {key: (row["version"], row["source"]) for key, row in self.catalog.items()},
            pins,
        )
