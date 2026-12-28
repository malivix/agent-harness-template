"""Run the target runner against a fake Cargo. Never build Rust code."""

import json
import os
import signal
import subprocess
import sys
import time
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
    if (root / "build-sleeps").exists():
        print("building", flush=True)
        with open(root / "build.pid", "w") as pid:
            pid.write(str(os.getpid()))
        import time
        time.sleep(60)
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
echo "{name} cwd=$(pwd) manifest=$CARGO_MANIFEST_DIR args=$*"
echo "{name} stderr" >&2
{body}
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

    def target(self, name, kind, code=0, body=""):
        exe = self.root / f"{name}-0123"
        exe.write_text(FAKE_TEST.format(name=name, code=code, body=body))
        exe.chmod(0o755)
        self.artifacts.append({
            "reason": "compiler-artifact",
            "manifest_path": str(self.package / "Cargo.toml"),
            "target": {"name": name, "kind": [kind], "src_path": str(self.package / f"{name}.rs")},
            "profile": {"test": True},
            "executable": str(exe),
        })

    def command(self, *args, cargo_args=("--locked", "--offline")):
        (self.root / "artifacts.jsonl").write_text(
            "".join(json.dumps(item) + "\n" for item in self.artifacts)
        )
        env = {k: v for k, v in os.environ.items() if k != "HARNESS_TEST_JOBS"}
        env["CARGO"] = str(self.cargo)
        env.update(self.extra_env)
        return [sys.executable, "-B", str(SCRIPT), *args, "--", *cargo_args], env

    extra_env = {}

    def run_script(self, *args, cargo_args=("--locked", "--offline")):
        command, env = self.command(*args, cargo_args=cargo_args)
        return subprocess.run(
            command, cwd=self.package, env=env, capture_output=True, text=True, timeout=30,
        )

    def hang(self):
        """A target that prints a line, records its pid and sleeps."""
        self.pid_file = self.root / "hang.pid"
        self.target("hang", "test", body=f'echo partial-line\nsleep 60 &\necho $! > "{self.pid_file}"\nwait')

    def assert_hang_stopped(self, pid_file=None):
        pid = int((pid_file or self.pid_file).read_text())
        for _ in range(50):
            try:
                os.kill(pid, 0)
            except ProcessLookupError:
                return
            time.sleep(0.1)
        os.kill(pid, signal.SIGKILL)
        self.fail("a child of the script outlived it")

    def start(self, *args):
        command, env = self.command(*args)
        return subprocess.Popen(
            command, cwd=self.package, env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
            text=True, start_new_session=True,
        )

    def wait_for(self, path):
        for _ in range(100):
            if path.exists() and path.read_text().strip():
                return
            time.sleep(0.1)
        self.fail(f"{path.name} never appeared")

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
        self.assertIn("Starting demo", result.stdout)
        self.assertIn("Starting slow", result.stdout)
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
        self.assertIn("failed: broken (exit 101)", result.stdout)

    def test_a_signal_stays_in_the_failure_line(self):
        self.target("demo", "lib", body="kill -ABRT $$")
        result = self.run_script("--jobs", "2")
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("failed: demo (signal: 6, SIGABRT)", result.stdout)

    def test_test_arguments_follow_the_cargo_separator(self):
        self.target("demo", "lib")
        result = self.run_script("--jobs", "2", cargo_args=("--locked", "--", "--test-threads=3"))
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn("demo cwd=", result.stdout)
        self.assertIn("args=--test-threads=3", result.stdout)
        self.assertEqual(
            self.calls(),
            ["test --locked --no-run --message-format=json-render-diagnostics",
             "test --locked --doc -- --test-threads=3"],
        )

    def test_the_deadline_stops_a_hanging_target(self):
        self.target("demo", "lib")
        self.hang()
        result = self.run_script("--jobs", "2", "--deadline-s", "2")
        self.assertEqual(result.returncode, 124)
        self.assertIn("deadline of 2 s", result.stdout)
        self.assertIn("unfinished: hang", result.stdout)
        self.assertIn("partial-line", result.stdout)
        self.assertRegex(
            result.stdout,
            r"note: the build took \d+ s of the time; a rerun does not repeat it",
        )
        self.assert_hang_stopped()

    def test_sigterm_stops_the_children(self):
        self.target("demo", "lib")
        self.hang()
        process = self.start("--jobs", "2")
        self.wait_for(self.pid_file)
        process.send_signal(signal.SIGTERM)
        output, _ = process.communicate(timeout=20)
        self.assertEqual(process.returncode, 143)
        self.assertIn("unfinished: hang", output)
        self.assertIn("partial-line", output)
        self.assert_hang_stopped()

    def test_sigint_exits_130(self):
        self.target("demo", "lib")
        self.hang()
        process = self.start("--jobs", "2")
        self.wait_for(self.pid_file)
        process.send_signal(signal.SIGINT)
        output, _ = process.communicate(timeout=20)
        self.assertEqual(process.returncode, 130)
        self.assertIn("unfinished: hang", output)
        self.assert_hang_stopped()

    def test_the_deadline_covers_the_build(self):
        self.target("demo", "lib")
        (self.root / "build-sleeps").write_text("")
        result = self.run_script("--jobs", "2", "--deadline-s", "2")
        self.assertEqual(result.returncode, 124, result.stdout + result.stderr)
        self.assertIn("deadline of 2 s", result.stdout)
        self.assertIn("unfinished: build", result.stdout)
        self.assertIn("note: no test ran; the next run goes on with the build", result.stdout)
        self.assertNotIn("demo cwd=", result.stdout)
        self.assert_hang_stopped(self.root / "build.pid")

    def test_a_signal_during_the_build_stops_it(self):
        self.target("demo", "lib")
        (self.root / "build-sleeps").write_text("")
        process = self.start("--jobs", "2")
        self.wait_for(self.root / "build.pid")
        process.send_signal(signal.SIGTERM)
        output, _ = process.communicate(timeout=20)
        self.assertEqual(process.returncode, 143, output)
        self.assertIn("unfinished: build", output)
        self.assertNotIn("Traceback", output)
        self.assert_hang_stopped(self.root / "build.pid")

    def test_one_job_runs_plain_cargo_test(self):
        (self.root / "plain-exit").write_text("101")
        result = self.run_script("--jobs", "1")
        self.assertEqual(result.returncode, 101)
        self.assertIn("plain cargo test", result.stdout)
        self.assertEqual(self.calls(), ["test --no-fail-fast --locked --offline"])

    def test_a_target_that_cannot_run_fails_the_run(self):
        self.target("demo", "lib")
        self.target("odd", "test")
        self.artifacts[1]["executable"] = str(self.root / "missing")
        result = self.run_script("--jobs", "2")
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("failed: odd (could not start)", result.stdout)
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
