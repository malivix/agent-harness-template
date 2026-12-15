"""Exercise the Linux tool setup with synthetic archives and no network."""

import hashlib
import io
import json
import os
import platform
import select
import shutil
import subprocess
import sys
import tarfile
import tempfile
import unittest
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from threading import Barrier

import tomllib

SCRIPTS = Path(__file__).resolve().parent
CATALOG = SCRIPTS / "ci_releases.toml"
LAUNCH = """import sys
sys.path.insert(0, ".")
import ci_releases
ci_releases.main("Linux", "x86_64")
"""


# Stop each child at its first real cache miss, before it can request bytes.
WAIT_FOR_MISSES = r"""
read_chunks = ci_releases.chunks
def wait_for_misses(path, limit):
    try:
        yield from read_chunks(path, limit)
    except FileNotFoundError:
        ci_releases.chunks = read_chunks
        print("miss", flush=True)
        assert sys.stdin.readline() == "go\n"
        raise
ci_releases.chunks = wait_for_misses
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
        self.store = Path(self.enterContext(tempfile.TemporaryDirectory())).resolve()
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

    def write_catalog(self):
        text = CATALOG.read_text()
        for key, row in tomllib.loads(text).items():
            for field in ("archive", "binary"):
                text = text.replace(
                    row["x86_64"][field], self.catalog[key]["x86_64"][field]
                )
        (self.root / CATALOG.name).write_text(text)

    def restore(
        self, scheduled=False, *, download=False, error=None, store=None, go=None
    ):
        self.write_catalog()
        flags = ["--download"] if download else ["--archives", str(self.cache)]
        if go is not None:
            flags.extend(["--go-tools", *go])
        result = subprocess.run(
            [sys.executable, "-I", "-B", "-c", LAUNCH, *flags],
            cwd=self.root,
            env={
                "PATH": str(self.root),
                "INTERNAL": "private",
                **({"HARNESS_RELEASE_CACHE": str(store)} if store else {}),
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

    def go_image(self):
        image = self.root / "go tools"
        image.mkdir()
        compiler = "go version go1.27.5 linux/amd64\n"
        go = self.root / "go"
        go.write_text(
            f"#!/bin/sh\ntest \"$*\" = version || exit 1\necho '{compiler.strip()}'\n"
        )
        go.chmod(0o755)
        self.go_files = {}
        for key in ("golangci-lint", "gotestsum", "govulncheck"):
            data = self.data + f"# {key}\n".encode()
            (image / key).write_bytes(data)
            self.go_files[key] = digest(data)
        lychee = self.pins.read_text().split("[tool.lychee]")[1].split("[tool.")[0]
        self.pins.write_text(
            "[tool.lychee]"
            + lychee
            + "".join(
                f'\n[tool.{key}]\nversion = "1.0.0"\ninstall = "go"\n'
                for key in self.go_files
            )
        )
        identity = [
            "go-pack-install-v1",
            platform.system(),
            platform.machine(),
            compiler,
            digest(self.pins.read_bytes()),
            self.go_files,
        ]
        return image, digest(json.dumps(identity, sort_keys=True).encode())

    def test_scheduled_go_and_lychee_have_separate_verified_records(self):
        image, pin = self.go_image()
        expected = {**self.go_files, "lychee": digest(self.data)}
        self.assertEqual(self.restore(True, go=(image, pin)), set(expected))
        self.assertEqual(
            {p.name for p in (self.tools / "sha256").iterdir()}, set(expected)
        )
        for key, value in expected.items():
            self.assertEqual(digest((self.tools / "bin" / key).read_bytes()), value)
            self.assertEqual((self.tools / "sha256" / key).read_text(), value + "\n")

    def test_bad_go_copy_keeps_lychee_without_any_go_records(self):
        image, pin = self.go_image()
        (image / "gotestsum").write_bytes(b"changed")
        self.assertEqual(self.restore(True, go=(image, pin)), {"lychee"})
        self.assertIn("tool cache miss (digest)", self.output)
        self.assertEqual(
            [p.name for p in (self.tools / "sha256").iterdir()], ["lychee"]
        )

    def test_missing_last_go_tool_discards_partial_copy_and_allows_retry(self):
        image, pin = self.go_image()
        last = image / "govulncheck"
        last.rename(self.root / last.name)
        self.assertEqual(self.restore(go=(image, pin)), set())
        self.assertFalse(self.tools.exists())
        (self.root / last.name).rename(last)
        self.assertEqual(self.restore(go=(image, pin)), set(self.go_files))
        self.assertFalse((self.root / "requested").exists())

    def test_bad_lychee_keeps_only_verified_go_tools(self):
        image, pin = self.go_image()
        self.files["lychee"].write_bytes(b"changed")
        self.assertEqual(self.restore(True, go=(image, pin)), set(self.go_files))
        self.assertFalse((self.tools / "sha256/lychee").exists())

    def test_go_restore_binds_the_complete_manifest(self):
        image, pin = self.go_image()
        self.pins.write_text(self.pins.read_text() + "\n# new revision\n")
        self.assertEqual(self.restore(True, go=(image, pin)), {"lychee"})
        self.assertIn("tool cache miss (digest)", self.output)

    def test_go_and_release_restore_rejects_bad_digest_before_download(self):
        image, _ = self.go_image()
        self.write_catalog()
        result = subprocess.run(
            [
                sys.executable,
                "-I",
                "-B",
                "-c",
                LAUNCH,
                "--download",
                "--scheduled",
                "--go-tools",
                image,
                "invalid",
            ],
            cwd=self.root,
            check=False,
            env={"PATH": str(self.root)},
            capture_output=True,
            timeout=10,
        )
        self.assertEqual(result.returncode, 2)
        self.assertIn(b"SHA-256", result.stderr)
        self.assertFalse((self.root / "requested").exists())
        self.assertFalse(self.tools.exists())

    def test_one_publisher_response_serves_four_cold_checkouts(self):
        self.check_cold_checkouts(is_first_request_a_failure=False)

    def test_waiters_share_the_retry_after_a_failed_download(self):
        self.check_cold_checkouts(is_first_request_a_failure=True)

    def check_cold_checkouts(self, *, is_first_request_a_failure):
        key = "cargo-deny"
        row = self.catalog[key]
        expected = "81813517b3878adf103a9899424baa813a5b7f2828a1bd4aaec2bc331181f0d8"
        self.pins.write_text(
            f'[tool.{key}]\nversion = "{row["version"]}"\n'
            f'source = "{row["source"]}"\nsha256 = "{expected}"\n'
        )
        self.write_catalog()
        self.curl.write_text(
            f"#!{sys.executable}\n"
            "import sys\n"
            "from pathlib import Path\n"
            f"publisher = Path({str(self.root)!r})\n"
            "with (publisher / 'requests').open('a') as log: log.write('request\\n')\n"
            f"if {is_first_request_a_failure}:\n"
            "    try: (publisher / 'failed').touch(exist_ok=False)\n"
            "    except FileExistsError: pass\n"
            "    else: sys.exit(28)\n"
            "(publisher / 'claimed').touch(exist_ok=False)\n"
            "sys.stdout.buffer.write((publisher / 'archives' / sys.argv[-1].split('/')[-1]).read_bytes())\n"
        )
        workers = self.enterContext(tempfile.TemporaryDirectory())
        roots = [shutil.copytree(self.root, Path(workers) / str(i)) for i in range(4)]
        barrier = Barrier(4, timeout=10)
        launch = LAUNCH.replace(
            "ci_releases.main", WAIT_FOR_MISSES + "ci_releases.main"
        )

        def restore(root):
            with subprocess.Popen(
                [sys.executable, "-I", "-B", "-c", launch, "--download"],
                cwd=root,
                env={"PATH": str(root), "HARNESS_RELEASE_CACHE": str(self.store)},
                stdin=subprocess.PIPE,
                stdout=subprocess.PIPE,
            ) as process:
                try:
                    self.assertTrue(select.select([process.stdout], [], [], 10)[0])
                    self.assertEqual(process.stdout.readline(), b"miss\n")
                    barrier.wait()
                    output, _ = process.communicate(b"go\n", timeout=20)
                    self.assertEqual(process.returncode, 0, output)
                finally:
                    if process.poll() is None:
                        process.kill()

        with ThreadPoolExecutor(max_workers=4) as pool:
            list(pool.map(restore, roots))
        self.assertEqual(
            (self.root / "requests").read_text(),
            "request\nrequest\n" if is_first_request_a_failure else "request\n",
        )
        installed = [
            root / ".harness/tools"
            for root in roots
            if (root / ".harness/tools").exists()
        ]
        self.assertEqual(len(installed), 3 if is_first_request_a_failure else 4)
        for tools in installed:
            self.assertEqual((tools / "bin" / key).read_bytes(), self.data)
            self.assertEqual((tools / "sha256" / key).read_text(), expected + "\n")

    def test_download_reuses_verified_archives_without_a_network(self):
        expected = {"cargo-deny", "cargo-llvm-cov"}
        self.assertEqual(self.restore(download=True, store=self.store), expected)
        shutil.rmtree(self.tools)
        self.curl.unlink()
        self.assertEqual(self.restore(download=True, store=self.store), expected)
        self.assertEqual(len(list(self.store.iterdir())), 2)

    def test_corrupt_cache_retries_one_download_and_recovers(self):
        expected = {"cargo-deny", "cargo-llvm-cov"}
        self.assertEqual(self.restore(download=True, store=self.store), expected)
        original = self.files["cargo-deny"].read_bytes()
        (cached,) = [f for f in self.store.iterdir() if f.read_bytes() == original]
        cached.write_bytes(b"partial")
        shutil.rmtree(self.tools)
        self.files["cargo-llvm-cov"].unlink()
        self.assertEqual(self.restore(download=True, store=self.store), expected)
        self.assertIn("cargo-deny release cache rejected", self.output)
        self.assertIn("cargo-llvm-cov release cache hit", self.output)
        self.assertEqual(cached.read_bytes(), original)
        self.assertNotIn(str(self.store), self.output)

    def test_oversized_cache_entry_still_tries_the_publisher(self):
        expected = {"cargo-deny", "cargo-llvm-cov"}
        self.assertEqual(self.restore(download=True, store=self.store), expected)
        shutil.rmtree(self.tools)
        for file in self.store.iterdir():
            with file.open("wb") as stream:
                stream.truncate(16 * 1024 * 1024 + 1)
        self.assertEqual(self.restore(download=True, store=self.store), expected)
        self.assertEqual(self.output.count("release cache rejected"), 2)

    def test_project_folder_cannot_be_a_worker_cache(self):
        project = self.root.resolve()
        self.assertIn("cargo-deny", self.restore(download=True, store=project))
        self.assertIn("release cache unavailable", self.output)
        self.assertFalse(list(project.glob("*.tar.gz")))

    def entry(self, key):
        return self.store / f"harness-{self.catalog[key]['x86_64']['archive']}.tar.gz"

    def warm_cache(self):
        self.restore(download=True, store=self.store)
        self.assertTrue(self.entry("cargo-deny").is_file())
        shutil.rmtree(self.tools)

    def test_offline_mode_ignores_a_warm_worker_cache(self):
        self.warm_cache()
        self.files["cargo-deny"].write_bytes(b"partial")
        (self.root / "requested").unlink()
        self.assertEqual(
            self.restore(store=self.store), {"cargo-llvm-cov", "cargo-nextest"}
        )
        self.assertFalse((self.root / "requested").exists())

    def test_failed_write_keeps_the_tool(self):
        entry = self.entry("cargo-deny")
        entry.mkdir()
        self.assertIn("cargo-deny", self.restore(download=True, store=self.store))
        self.assertIn("cargo-deny release cache write failed", self.output)
        self.assertTrue(entry.is_dir())

    def test_bad_download_stays_out_of_the_worker_cache(self):
        self.files["cargo-llvm-cov"].write_bytes(b"partial")
        self.assertEqual(self.restore(download=True, store=self.store), {"cargo-deny"})
        self.assertEqual(list(self.store.iterdir()), [self.entry("cargo-deny")])

    def test_warm_cache_cannot_override_a_changed_project_pin(self):
        self.warm_cache()
        version = self.catalog["cargo-deny"]["version"]
        self.pins.write_text(self.pins.read_text().replace(version, version + "-new"))
        self.assertEqual(
            self.restore(download=True, store=self.store), {"cargo-llvm-cov"}
        )
        self.assertIn("cargo-deny release miss (pin or target)", self.output)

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
