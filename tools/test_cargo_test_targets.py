"""Run the target runner against a fake Cargo. Never build Rust code."""

import json
import os
import subprocess
import sys
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory

SCRIPT = Path(__file__).with_name("cargo_test_targets.py").resolve()

FAKE_CARGO = """#!{python}
import json, os, sys
from pathlib import Path
root = Path(__file__).parent
with open(root / "calls.txt", "a") as calls:
    calls.write(" ".join(sys.argv[1:]) + "\\n")
if "--no-run" in sys.argv:
    if (root / "build-fails").exists():
        print("error: build failed", file=sys.stderr)
        sys.exit(101)
    for line in (root / "artifacts.jsonl").read_text().splitlines():
        print(line)
    print(json.dumps({{"reason": "build-finished", "success": True}}))
    sys.exit(0)
if "--doc" in sys.argv:
    print("Doc-tests demo")
    sys.exit(int((root / "doc-exit").read_text()) if (root / "doc-exit").exists() else 0)
print("plain cargo test")
sys.exit(int((root / "plain-exit").read_text()) if (root / "plain-exit").exists() else 0)
"""

FAKE_TEST = """#!/bin/sh
echo "{name} cwd=$(pwd) manifest=$CARGO_MANIFEST_DIR"
echo "{name} stderr" >&2
exit {code}
"""


class TargetRunner(unittest.TestCase):
    def setUp(self):
        folder = TemporaryDirectory(prefix="test targets ")
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.package = self.root / "package"
        self.package.mkdir()
        (self.package / "Cargo.toml").write_text("[package]\nname='demo'\n")
        self.cargo = self.root / "cargo"
        self.cargo.write_text(FAKE_CARGO.format(python=sys.executable))
        self.cargo.chmod(0o755)
        self.artifacts = []

    def target(self, name, kind, code=0):
        exe = self.root / f"{name}-0123"
        exe.write_text(FAKE_TEST.format(name=name, code=code))
        exe.chmod(0o755)
        self.artifacts.append({
            "reason": "compiler-artifact",
            "manifest_path": str(self.package / "Cargo.toml"),
            "target": {"name": name, "kind": [kind], "src_path": str(self.package / f"{name}.rs")},
            "profile": {"test": True},
            "executable": str(exe),
        })

    def run_script(self, *args):
        (self.root / "artifacts.jsonl").write_text(
            "".join(json.dumps(item) + "\n" for item in self.artifacts)
        )
        env = {k: v for k, v in os.environ.items() if k != "HARNESS_TEST_JOBS"}
        env["CARGO"] = str(self.cargo)
        return subprocess.run(
            [sys.executable, "-B", str(SCRIPT), *args, "--", "--locked", "--offline"],
            cwd=self.package,
            env=env,
            capture_output=True,
            text=True,
            timeout=30,
        )

    def calls(self):
        return (self.root / "calls.txt").read_text().splitlines()

    def test_all_targets_pass(self):
        self.target("demo", "lib")
        self.target("slow", "test")
        result = self.run_script("--jobs", "2")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        for name in ["demo", "slow"]:
            self.assertIn(f"{name} cwd={self.package.resolve()}", result.stdout)
            self.assertIn(f"manifest={self.package}", result.stdout)
            self.assertIn(f"{name} stderr", result.stdout)
        self.assertIn("Doc-tests demo", result.stdout)
        self.assertEqual(
            self.calls(),
            ["test --locked --offline --no-run --message-format=json-render-diagnostics",
             "test --locked --offline --doc"],
        )

    def test_one_failed_target_fails_the_run(self):
        self.target("demo", "lib")
        self.target("broken", "test", code=101)
        self.target("other", "test")
        result = self.run_script("--jobs", "2")
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("broken stderr", result.stdout)
        self.assertIn("other cwd=", result.stdout, "a failure must not hide later targets")
        self.assertIn("failed: broken", result.stdout)

    def test_one_job_runs_plain_cargo_test(self):
        (self.root / "plain-exit").write_text("101")
        result = self.run_script("--jobs", "1")
        self.assertEqual(result.returncode, 101)
        self.assertIn("plain cargo test", result.stdout)
        self.assertEqual(self.calls(), ["test --locked --offline"])

    def test_a_target_that_cannot_run_fails_the_run(self):
        self.target("demo", "lib")
        self.target("odd", "test")
        del self.artifacts[1]["target"]["src_path"]
        result = self.run_script("--jobs", "2")
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("failed: odd", result.stdout)
        self.assertIn("demo cwd=", result.stdout)

    def test_failed_doc_tests_fail_the_run(self):
        self.target("demo", "lib")
        (self.root / "doc-exit").write_text("101")
        result = self.run_script("--jobs", "2")
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("failed: doc-tests", result.stdout)

    def test_failed_build_runs_no_target(self):
        self.target("demo", "lib")
        (self.root / "build-fails").write_text("")
        result = self.run_script("--jobs", "2")
        self.assertEqual(result.returncode, 101)
        self.assertIn("error: build failed", result.stderr)
        self.assertNotIn("demo cwd=", result.stdout)

    def test_no_test_target_is_an_error(self):
        result = self.run_script("--jobs", "2")
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("no test target", result.stdout + result.stderr)

    def test_jobs_come_from_the_environment(self):
        self.target("demo", "lib")
        (self.root / "artifacts.jsonl").write_text(json.dumps(self.artifacts[0]) + "\n")
        env = dict(os.environ, CARGO=str(self.cargo), HARNESS_TEST_JOBS="0")
        result = subprocess.run(
            [sys.executable, "-B", str(SCRIPT)], cwd=self.package, env=env,
            capture_output=True, text=True, timeout=30,
        )
        self.assertEqual(result.returncode, 2)
        self.assertIn("HARNESS_TEST_JOBS", result.stderr)


if __name__ == "__main__":
    unittest.main()
