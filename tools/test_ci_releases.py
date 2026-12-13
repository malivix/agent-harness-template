"""Exercise the Linux tool setup with synthetic archives and no network."""

import contextlib
import hashlib
import io
import os
import subprocess
import tarfile
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import tomllib

from tools import ci_releases as releases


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
        self.catalog = releases.catalog()
        self.files = {}
        self.data = b"#!/bin/sh\ntouch executed\n"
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
                ]
            )
            if key == "cargo-llvm-cov":
                lines.append('version_args = ["llvm-cov", "--version"]')
        self.pins.write_text("\n".join(lines))

    def restore(self, scheduled=False):
        with patch.object(releases, "catalog", return_value=self.catalog):
            releases.restore(self.root, self.cache, "x86_64", scheduled)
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
        self.catalog["cargo-deny"]["x86_64"]["binary"] = "0" * 64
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
        with patch.object(releases, "read_output") as fetch:
            releases.restore(self.root, None, "x86_64", False)
        fetch.assert_not_called()
        self.assertFalse(self.tools.exists())

    def test_scheduled_job_enables_lychee(self):
        with (
            patch.dict(os.environ, GITHUB_JOB="scheduled"),
            patch.object(releases.platform, "system", return_value="Linux"),
            patch.object(releases.platform, "machine", return_value="x86_64"),
            patch.object(releases.sys, "argv", ["setup", "--download"]),
            patch.object(releases, "restore") as restore,
        ):
            releases.main()
        restore.assert_called_once_with(Path.cwd(), None, "x86_64", True)

    def test_invalid_pins_stop_before_any_download(self):
        self.pins.write_text('tool = "bad"')
        with (
            patch.object(releases, "read_output") as fetch,
            self.assertRaisesRegex(SystemExit, "tools.toml"),
        ):
            releases.restore(self.root, None, "x86_64", False)
        fetch.assert_not_called()
        self.assertFalse(self.tools.exists())

    def test_linked_state_never_receives_tools(self):
        self.tools.parent.symlink_to(self.cache)
        with self.assertRaises(SystemExit):
            self.restore()
        self.assertFalse((self.cache / "tools").exists())

    def test_explicit_download_pin_never_uses_the_release(self):
        self.pins.write_text(
            self.pins.read_text().replace(
                "[tool.cargo-deny]", '[tool.cargo-deny]\nsha256 = "' + "a" * 64 + '"'
            )
        )
        self.assertEqual(self.restore(), {"cargo-llvm-cov", "cargo-nextest"})

    def test_archive_limit_and_missing_file_are_local_misses(self):
        self.files["cargo-deny"].unlink()
        with self.files["cargo-llvm-cov"].open("wb") as file:
            file.truncate(releases.MAX_ARCHIVE + 1)
        self.assertEqual(self.restore(), {"cargo-nextest"})

    def test_miss_names_the_failed_hash_without_printing_the_path(self):
        self.files["cargo-deny"].write_bytes(b"bad")
        self.catalog["cargo-nextest"]["x86_64"]["binary"] = "0" * 64
        output = io.StringIO()
        with contextlib.redirect_stdout(output):
            self.restore()
        self.assertIn("cargo-deny release miss (archive digest)", output.getvalue())
        self.assertIn(
            "cargo-nextest release miss (executable digest)", output.getvalue()
        )
        self.assertNotIn(str(self.cache), output.getvalue())

    def test_existing_state_is_untouched(self):
        self.tools.mkdir(parents=True)
        with self.assertRaises(SystemExit):
            self.restore()
        self.assertEqual(list(self.tools.iterdir()), [])

    def test_timeout_keeps_the_other_tools(self):
        def fetch(args, limit, timeout, env):
            self.assertEqual(set(env), {"PATH"})
            self.assertIn("--proto-redir", args)
            self.assertEqual(args[1], "-q")
            url = args[-1]
            if "cargo-nextest" in url:
                raise subprocess.TimeoutExpired(args, timeout)
            return (self.cache / url.split("/")[-1]).read_bytes()

        with (
            patch.object(releases, "catalog", return_value=self.catalog),
            patch.object(releases, "read_output", side_effect=fetch),
        ):
            releases.restore(self.root, None, "x86_64", False)
        self.assertEqual(
            {p.name for p in (self.tools / "bin").iterdir()},
            {"cargo-deny", "cargo-llvm-cov"},
        )

    def test_catalog_matches_the_shipped_pins(self):
        project = Path(__file__).resolve().parents[1]
        rows = tomllib.loads((project / "packs/rust/pack.toml").read_text())["tools"]
        for row in rows:
            self.assertTrue(
                releases.matches(
                    row["name"],
                    {k: v for k, v in row.items() if k != "name"},
                    self.catalog[row["name"]],
                )
            )
