"""Exercise the image restore without installing anything."""

import hashlib
import os
import subprocess
import sys
import tempfile
import unittest
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from tools.bounded_output import read_output

SCRIPT = Path(__file__).with_name("ci_tools.py").resolve()
TOOLS = ("cargo-deny", "cargo-llvm-cov", "cargo-nextest")


class Deadline(unittest.TestCase):
    def test_a_silent_or_unfinished_process_ends_at_the_deadline(self):
        for code in ("", "import os; os.close(1); "):
            with self.subTest(code=code), self.assertRaises(subprocess.TimeoutExpired):
                sleep = f"{code}import time; time.sleep(5)"
                read_output([sys.executable, "-c", sleep], 10, 0.5)


class Restore(unittest.TestCase):
    def setUp(self):
        work = tempfile.TemporaryDirectory()
        self.addCleanup(work.cleanup)
        names = ("HOME", "PATH", "RUSTUP_HOME", "RUSTUP_TOOLCHAIN")
        self.env = {name: os.environ[name] for name in names if name in os.environ}
        self.root = Path(work.name)
        self.cache = self.root / "image"
        self.cache.mkdir()
        self.target = self.root / ".harness/tools"
        self.pins = self.root / "harness/tools.toml"
        self.pins.parent.mkdir()
        self.pins.write_text(
            "".join(
                f'[tool.{key}]\nversion = "1.2.3"\nsource = "https://example.test/{key}"\n'
                for key in (*TOOLS, "lychee")
            )
        )
        for key in TOOLS:
            (self.cache / key).write_text(
                f"#!/bin/sh\ntouch executed\necho {key} 1.2.3\n"
            )
            (self.cache / key).chmod(0o755)
        self.pin = self.run_tool("--fingerprint").strip()
        self.assertRegex(self.pin, "^[a-f0-9]{64}$")
        self.assertFalse(self.target.exists())

    def run_tool(self, arg, status=0, *, mode="--expect"):
        result = subprocess.run(
            [
                sys.executable,
                "-I",
                "-B",
                SCRIPT,
                self.cache,
                *([arg] if arg == "--fingerprint" else [mode, arg]),
            ],
            cwd=self.root,
            env=self.env,
            check=False,
            capture_output=True,
            text=True,
            timeout=10,
        )
        self.assertEqual(result.returncode, status, result.stderr)
        self.assertFalse((self.root / "executed").exists())
        if mode == "--require" and status == 2:
            self.assertIn("use the SHA-256 from the trusted build", result.stderr)
        if mode == "--require" and status == 1:
            self.assertEqual(result.stdout, "")
            self.assertFalse(self.target.exists())
            self.assertNotIn("Run the normal installer", result.stderr)
            return result.stderr
        return result.stdout

    def test_concurrent_staging_keeps_both_versions_and_private_installs(self):
        store = self.root / "store"
        store.mkdir()
        with ThreadPoolExecutor(4) as pool:
            results = list(
                pool.map(lambda _: self.run_tool(store, mode="--stage"), range(4))
            )
        self.assertEqual(results, [self.pin + "\n"] * 4)
        old = store / self.pin
        (self.cache / TOOLS[0]).write_text("new build")
        new = store / self.run_tool(store, mode="--stage").strip()
        self.assertNotEqual(new, old)
        self.assertEqual(len(list((store / "objects").iterdir())), 4)
        for key in TOOLS:
            self.assertEqual((old / key).samefile(new / key), key != TOOLS[0])
            self.assertFalse((new / key).samefile(self.cache / key))
        self.cache = old
        self.run_tool(self.pin, mode="--require")
        for key in TOOLS:
            self.assertFalse((old / key).samefile(self.target / "bin" / key))

    def test_incomplete_store_refuses_collisions_and_retries(self):
        store = self.root / "store"
        objects = store / "objects"
        objects.mkdir(parents=True)
        last = self.cache / TOOLS[-1]
        conflict = objects / hashlib.sha256(last.read_bytes()).hexdigest()
        conflict.write_text("wrong")
        conflict.chmod(0o444)
        self.assertEqual(self.run_tool(store, 1, mode="--stage"), "")
        self.assertFalse((store / self.pin).exists())
        self.assertEqual(conflict.read_text(), "wrong")
        conflict.unlink()
        self.assertEqual(self.run_tool(store, mode="--stage").strip(), self.pin)
        image = store / self.pin
        (image / "extra").touch()
        self.assertEqual(self.run_tool(store, 1, mode="--stage"), "")
        (image / "extra").unlink()
        (image / last.name).unlink()
        self.assertEqual(self.run_tool(store, 1, mode="--stage"), "")
        (image / last.name).symlink_to(conflict)
        self.assertEqual(self.run_tool(store, 1, mode="--stage"), "")
        self.assertTrue((image / last.name).is_symlink())
        self.assertFalse(self.target.exists())

    def test_store_rejects_links_and_relative_paths(self):
        store = self.root / "store"
        store.mkdir()
        link = self.root / "linked"
        link.symlink_to(store)
        for path in (link, "store", self.root / "missing"):
            self.assertEqual(self.run_tool(path, 1, mode="--stage"), "")
        (store / "objects").symlink_to(self.cache)
        self.assertEqual(self.run_tool(store, 1, mode="--stage"), "")
        self.assertEqual(sorted(p.name for p in self.cache.iterdir()), sorted(TOOLS))

    def test_required_image_restores_all_three(self):
        message = self.run_tool(self.pin, mode="--require")
        self.assertIn("restored three Rust pack tools", message)
        for key in TOOLS:
            self.assertEqual(
                (self.target / "bin" / key).read_bytes(),
                (self.cache / key).read_bytes(),
            )

    def test_required_image_refuses_a_miss_before_installation(self):
        (self.cache / TOOLS[-1]).write_bytes(b"changed")
        reason = self.run_tool(self.pin, 1, mode="--require")
        self.assertIn("tool-image:", reason)
        self.assertIn("digest", reason)
        self.miss()
        (self.cache / TOOLS[-1]).unlink()
        reason = self.run_tool(self.pin, 1, mode="--require")
        self.assertIn("FileNotFoundError", reason)
        self.miss()

    def test_empty_required_digest_is_an_input_error(self):
        self.run_tool("", 2, mode="--require")
        self.assertFalse((self.root / ".harness").exists())

    def test_only_verified_tools_get_new_records(self):
        (self.cache / "cargo").write_bytes(b"extra")
        self.assertIn("restored", self.run_tool(self.pin))
        for folder in ("bin", "sha256"):
            self.assertEqual(
                sorted(p.name for p in (self.target / folder).iterdir()), list(TOOLS)
            )
        for key in TOOLS:
            data = (self.cache / key).read_bytes()
            program = self.target / "bin" / key
            self.assertEqual(program.read_bytes(), data)
            self.assertTrue(program.stat().st_mode & 0o100)
            record = self.target / "sha256" / key
            self.assertEqual(
                record.read_text().strip(), hashlib.sha256(data).hexdigest()
            )
        (self.cache / TOOLS[0]).write_bytes(b"later edit")
        self.assertNotEqual(
            (self.target / "bin" / TOOLS[0]).read_bytes(), b"later edit"
        )

    def miss(self):
        self.assertIn("miss", self.run_tool(self.pin))
        self.assertFalse(self.target.exists())

    def test_changed_binary_and_matching_sidecar(self):
        program = self.cache / TOOLS[-1]
        program.write_bytes(program.read_bytes() + b"# edit")
        records = self.cache.parent / "sha256"
        records.mkdir()
        (records / program.name).write_text(
            hashlib.sha256(program.read_bytes()).hexdigest()
        )
        self.miss()

    def test_source_change_with_unchanged_version(self):
        self.pins.write_text(
            self.pins.read_text().replace("example.test", "other.test")
        )
        self.miss()

    def test_invalid_fingerprint_cannot_request_an_install(self):
        self.run_tool("abc", status=2)
        self.assertFalse(self.target.exists())

    def test_another_tool_kind_cannot_get_a_cargo_fingerprint(self):
        self.pins.write_text(
            self.pins.read_text().replace("version =", 'install = "npm"\nversion =', 1)
        )
        self.run_tool("--fingerprint", status=1)
        self.miss()

    def test_invalid_tool_table_falls_back_to_installer(self):
        self.pins.write_text("tool = 1")
        self.miss()

    def test_missing_and_linked_tools(self):
        program = self.cache / TOOLS[-1]
        moved = program.rename(self.root / "outside")
        self.miss()
        program.symlink_to(moved)
        self.miss()

    def test_reject_used_checkout_and_linked_state(self):
        self.target.mkdir(parents=True)
        self.run_tool(self.pin, status=1)
        self.target.rmdir()
        self.target.parent.rmdir()
        self.target.parent.symlink_to(self.cache, target_is_directory=True)
        self.run_tool(self.pin, status=1)
        self.assertFalse((self.cache / "tools").exists())

    def test_linked_pin_file_is_a_miss(self):
        real = self.pins.rename(self.root / "other")
        self.pins.symlink_to(real)
        self.miss()

    def test_large_pin_file_is_a_miss_before_toml_parse(self):
        with self.pins.open("ab") as pins:
            pins.write(b" " * (1024 * 1024))
        self.run_tool("--fingerprint", status=1)
        self.miss()

    def test_large_binary_is_a_miss(self):
        with (self.cache / TOOLS[0]).open("ab") as cached:
            cached.truncate(128 * 1024 * 1024 + 1)
        self.run_tool("--fingerprint", status=1)
        self.miss()

    def compiler(self, body):
        rustc = self.root / "rustc"
        rustc.write_text("#!/bin/sh\n" + body + "\n")
        rustc.chmod(0o755)
        self.env.update(
            PATH=str(self.root) + os.pathsep + os.environ["PATH"],
            UNRELATED_TOKEN="marker",
        )

    def test_compiler_identity_and_environment(self):
        self.compiler('test -z "$UNRELATED_TOKEN" || exit 1\necho compiler-a')
        self.pin = self.run_tool("--fingerprint").strip()
        self.compiler("echo compiler-b")
        self.miss()

    def test_compiler_identity_changed(self):
        self.compiler("echo another-version")
        self.miss()

    def test_oversize_compiler_report(self):
        self.compiler("printf '%17000s' x")
        self.run_tool("--fingerprint", status=1)
        self.miss()
