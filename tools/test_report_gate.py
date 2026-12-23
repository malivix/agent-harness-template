"""Check the commit report with real runs and altered copies."""

import json
import os
import subprocess
import sys
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory

HARNESS = Path(__file__).resolve().parents[1] / "runner/target/debug/harness"
GIT_INIT = ("git", "init", "--quiet", "--template=", "-b", "main")


def run(root, *command, expected=0):
    result = subprocess.run(
        command, cwd=root, check=False, env={"HOME": str(root), "PATH": os.environ["PATH"]},
        capture_output=True, text=True, timeout=45, stdin=subprocess.DEVNULL,
    )
    output = result.stdout + result.stderr
    if result.returncode != expected:
        raise RuntimeError(f"{command} returned {result.returncode}, expected {expected}\n{output}")
    return output


def commit(root, message):
    identity = ("-c", "user.name=Trial", "-c", "user.email=t@example.invalid")
    run(root, "git", *identity, "commit", "-qm", message)


def quality_row(step, mode="gate"):
    return (
        f'[[row]]\nqm = "QM-38"\nstep = "{step}"\ntier = "fast"\n'
        f'mode = "{mode}"\nstage = "{mode}"\nthreshold = "0"\ndirection = "down"\ntool = "sh"\n'
    )


def write_project(root, workspace, steps, rows):
    (root / "harness").mkdir(parents=True)
    (root / "AGENTS.md").write_text(
        "# Probe\n\nSynthetic project.\n\n## Safety\n\nUse local data.\n\n"
        "## Commands\n\nRun the test.\n\n## Where things live\n\nSee src.\n\n"
        "## How to work\n\nTest first.\n\n## Done means\n\nThe test passes.\n"
    )
    (root / "CLAUDE.md").write_text("@AGENTS.md\n")
    (root / ".gitignore").write_text(".artifacts/\n.harness/\ntarget/\n")
    (root / "harness/project.toml").write_text(workspace)
    (root / "harness/gates.toml").write_text('version = 1\n[repo]\ndefault_branch = "main"\n' + steps)
    (root / "harness/quality.toml").write_text("version = 1\n" + rows)


def prepare(root):
    steps = rows = ""
    for step, command, mode, options in (
        ("unit", "test ! -f broken", "gate", ""),
        ("style", "echo notice", "report", "report_only = true\n"),
        ("build", "true", "gate", 'when_changed = ["web/**"]\n'),
        ("audit", "true", "gate", "defer_to_ci = true\n"),
    ):
        steps += (
            f'[[fast]]\nid = "{step}"\nprogram = "sh"\nargs = ["-c", "{command}"]\n'
            f'measure = "QM-38"\ntimeout_s = 5\n{options}'
        )
        if mode == "report":
            steps += 'parser = "lines"\npattern = "^(?P<msg>notice)$"\n'
        else:
            steps += 'parser = "exit-code"\n'
        rows += quality_row(step, mode)
    run(root, *GIT_INIT)
    write_project(root, '[workspace]\nlayout = "repo"\nvcs = "git"\ndefault_branch = "main"\n', steps, rows)
    run(root, "git", "add", "--", "AGENTS.md", "CLAUDE.md", ".gitignore", "harness")
    commit(root, "chore: configure the checks")
    run(root, "git", "switch", "-qc", "codex/sample")
    (root / "note").write_text("one\n")
    run(root, "git", "add", "--", "note")
    commit(root, "docs: add a note")


UNITS = """[workspace]
layout = "monorepo"
vcs = "git"

[[unit]]
name = "app"
path = "apps/*"
"""

UNIT_STEP = """[[fast]]
id = "quick"
program = "sh"
args = ["-c", 'test ! -f "$0/broken"', "{packages}"]
scope = "changed-units"
parser = "exit-code"
measure = "QM-38"
timeout_s = 5
"""


class GateReport(unittest.TestCase):
    def setUp(self):
        work = TemporaryDirectory()
        self.addCleanup(work.cleanup)
        self.root = Path(work.name).resolve()
        prepare(self.root)

    def verify(self, *flags, expected=0):
        self.head = run(self.root, "git", "rev-parse", "HEAD").strip()
        output = run(self.root, HARNESS, "verify", "fast", *flags, expected=expected)
        folder = Path(output.split(" skipped. Logs: ")[1].splitlines()[0])
        self.path = folder / "gate.json"
        return json.loads(self.path.read_bytes())

    def read_report(self, expected, tier="fast", head=None):
        tool = Path(__file__).with_name("report_gate.py").resolve()
        result = subprocess.run(
            [sys.executable, "-B", tool, tier, head or self.head, self.path.parent],
            cwd=self.root, check=False, text=True, capture_output=True, timeout=5,
        )
        self.assertEqual(result.returncode, expected, result.stderr)
        if expected == 2:
            self.assertEqual(result.stdout, "")
            self.assertIn("help:", result.stderr)
        return result.stdout

    def test_names_scope_and_each_exception(self):
        self.verify()
        before = self.path.read_bytes()
        report = self.read_report(0)
        for detail in (self.head, self.path.parent.name, "4 passed", "PASS 3", "REPORT 1",
                       "REPORT style 1 findings", "SKIP build no changed path matches",
                       "SKIP generated-drift no harness/policy.toml", "DEFER audit runs with --ci"):
            self.assertIn(detail, report)
        self.assertNotIn(str(self.root), report)
        self.assertEqual(before, self.path.read_bytes())

    def test_rejects_other_scope(self):
        self.verify()
        self.read_report(2, tier="full")
        self.read_report(2, head="b" * 40)
        self.verify("--step", "unit")
        self.read_report(2)
        (self.root / "note").write_text("local edits")
        self.verify()
        self.read_report(2)

    def test_failure_then_successful_partial_retry(self):
        (self.root / "broken").touch()
        run(self.root, "git", "add", "broken")
        commit(self.root, "test: plant a failure")
        gate = self.verify(expected=1)
        self.assertIn("FAIL unit 1 failing findings", self.read_report(1))
        gate["lines"].insert(4, "private-command-output")
        self.path.write_text(json.dumps(gate))
        self.assertNotIn("private", self.read_report(1))
        gate["lines"].insert(4, "PASS      extra: 1 examined in 0.1 s")
        self.path.write_text(json.dumps(gate))
        self.read_report(2)
        self.verify("--step", "style")
        self.read_report(2)

    def test_distinguishes_advisory_failure_and_passing_findings(self):
        gate = self.verify()
        gate["lines"][3] += ", 2 findings on rows that do not gate"
        gate["lines"][4] = "REPORT    style: was FAIL: 3 failing findings"
        self.path.write_text(json.dumps(gate))
        result = self.read_report(1)
        self.assertIn("PASS unit 2 findings", result)
        self.assertIn("REPORT style was FAIL 3 failing findings", result)
        self.assertIn("exit 0", result)

    def test_partial_lists_require_private_review_without_losing_the_count(self):
        gate = self.verify()
        prefix = "PASS      test-lists: 2 examined in 0.1 s, 1 findings on rows that do not gate"
        for label in (prefix, "REPORT    test-lists: 1 findings, 2 examined in 0.1 s"):
            gate["lines"][3] = label + ", partial lists: web not compared, PRIVATE-TOOL is not installed"
            self.path.write_text(json.dumps(gate))
            report = self.read_report(1)
            self.assertIn("1 findings", report)
            self.assertIn("inspect gate.json lines[3] privately", report)
            self.assertNotIn("PRIVATE", report)
        gate["lines"][3] = ("REPORT    test-lists: was UNKNOWN: head test collection failed, "
                            "partial lists: web not compared, head list failed")
        self.path.write_text(json.dumps(gate))
        self.assertIn("was UNKNOWN", self.read_report(1))
        for bad in (prefix + ", partial lists: ", prefix + ", unknown detail",
                    prefix.replace("2 examined", "0 examined") + ", partial lists: web not compared, missing"):
            gate["lines"][3] = bad
            self.path.write_text(json.dumps(gate))
            self.read_report(2)

    def test_rejects_bad_record(self):
        gate = self.verify()
        lines = gate["lines"]
        for edits in (
            {"staged": True}, {"clean": 1}, {"code": False}, {"code": 1},
            {"steps": None}, {"advisory": "no VCS"}, {"extra": True},
            {"lines": lines[1:]}, {"lines": [lines[1], *lines[1:]]},
            {"lines": [*lines[:-1], lines[-1].replace("4 passed", "5 passed")]},
            {"lines": [*lines[:-1], lines[-1] + "1"]},
            {"lines": [*lines[:5], "SKIP      build: ", *lines[6:]]},
            {"lines": [*lines[:4], "REPORT    style: omitted", *lines[5:]]},
        ):
            with self.subTest(fields=edits.keys()):
                self.path.write_text(json.dumps(gate | edits))
                self.read_report(2)
        self.path.write_text('{"code":1,' + json.dumps(gate)[1:])
        self.read_report(2)
        self.path.unlink()
        self.read_report(2)

    def test_require_review_for_unusual_rows(self):
        gate = self.verify()
        lines = gate["lines"]
        for label, detail in (("GATE-DIFF", "private reason"), ("UNKNOWN", "examined nothing")):
            added = [f"{label:9} other: {detail}", *lines]
            if label == "UNKNOWN":
                added[-1] = added[-1].replace("0 unknown", "1 unknown")
            self.path.write_text(json.dumps(gate | {"lines": added, "code": int(label == "UNKNOWN")}))
            report = self.read_report(1)
            self.assertIn(f"{label} other", report)
            self.assertNotIn("private reason", report)
        self.path.write_text(json.dumps(gate | {"lines": [lines[4], lines[-1].replace(
            "4 passed, 0 failed, 0 unknown, 1 deferred, 2 skipped",
            "1 passed, 0 failed, 0 unknown, 0 deferred, 0 skipped",
        )]}))
        self.assertIn("PASS 0", self.read_report(1))

    def test_reason_belongs_to_the_step_status(self):
        gate = self.verify()
        gate["lines"][6] = "DEFER     audit: no changed path matches"
        self.path.write_text(json.dumps(gate))
        self.assertIn("inspect gate.json lines[6]", self.read_report(1))

    def test_input_must_be_a_regular_file(self):
        self.verify()
        saved = self.path.rename(self.root / "saved")
        self.path.symlink_to(saved)
        self.read_report(2)

    def test_names_failed_unit(self):
        self.root = self.root / "units"
        write_project(self.root, UNITS, UNIT_STEP, quality_row("quick"))
        for name in ("api", "web"):
            (self.root / "apps" / name).mkdir(parents=True)
            (self.root / "apps" / name / "part.py").write_text("value = 1\n")
        run(self.root, *GIT_INIT)
        run(self.root, "git", "add", "--", "harness", "apps", "AGENTS.md", "CLAUDE.md", ".gitignore")
        commit(self.root, "test: configure two units")
        run(self.root, "git", "switch", "-qc", "codex/web")
        (self.root / "apps/web/broken").touch()
        run(self.root, "git", "add", "--", "apps/web/broken")
        commit(self.root, "test: plant a failure in web")
        self.verify("--all-units", expected=1)
        self.assertIn("FAIL quick@web", self.read_report(1))

    def test_same_millisecond_run_name(self):
        gate = self.verify()
        folder = self.path.parent
        for suffix in ("-2", "-100"):
            destination = folder.with_name(folder.name + suffix)
            destination.mkdir()
            self.path = destination / "gate.json"
            self.path.write_text(json.dumps(gate).replace(folder.name, destination.name))
            self.assertIn(destination.name, self.read_report(0))
