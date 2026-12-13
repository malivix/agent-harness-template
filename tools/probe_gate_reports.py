"""Compare fast summaries with the gate records in a temporary Git repository."""

import json
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory

if __package__:
    from .probe_feedback import fixture
    from .probe_local_checks import GIT_INIT, HARNESS, install, run
else:
    from probe_feedback import fixture
    from probe_local_checks import GIT_INIT, HARNESS, install, run


def commit(root, message):
    identity = ("-c", "user.name=Trial", "-c", "user.email=t@example.invalid")
    run(root, "git", *identity, "commit", "-qm", message)


def prepare(root, *, style_options="report_only = true\n"):
    run(root, *GIT_INIT)
    fixture(root)
    (root / "src/broken").unlink()
    (root / ".gitignore").write_text(".artifacts/\n.harness/\ntarget/\n")
    (root / "harness/project.toml").write_text(
        '[workspace]\nlayout = "repo"\nvcs = "git"\ndefault_branch = "main"\n'
    )
    gates = 'version = 1\n[repo]\ndefault_branch = "main"\n'
    quality = "version = 1\n"
    for step, command, mode, options in (
        ("unit", "test ! -f broken", "gate", ""),
        ("style", "echo notice", "report", style_options),
        ("build", "true", "gate", 'when_changed = ["web/**"]\n'),
        ("audit", "true", "gate", "defer_to_ci = true\n"),
    ):
        gates += (
            f'[[fast]]\nid = "{step}"\nprogram = "sh"\nargs = ["-c", "{command}"]\n'
            f'measure = "QM-38"\ntimeout_s = 5\n{options}'
        )
        if mode == "report":
            gates += 'parser = "lines"\npattern = "^(?P<msg>notice)$"\n'
        else:
            gates += 'parser = "exit-code"\n'
        quality += (
            f'[[row]]\nqm = "QM-38"\nstep = "{step}"\ntier = "fast"\n'
            f'mode = "{mode}"\nstage = "{mode}"\nthreshold = "0"\ndirection = "down"\ntool = "sh"\n'
        )
    (root / "harness/gates.toml").write_text(gates)
    (root / "harness/quality.toml").write_text(quality)
    config = ("harness/project.toml", "harness/gates.toml", "harness/quality.toml")
    run(root, "git", "add", "--", "AGENTS.md", "CLAUDE.md", ".gitignore", *config)
    commit(root, "chore: configure the checks")
    run(root, "git", "switch", "-qc", "codex/sample")
    (root / "note").write_text("one\n")
    run(root, "git", "add", "--", "note")
    commit(root, "docs: add a note")


class DeliveryInstructions(unittest.TestCase):
    def test_installed_reporting_fields(self):
        with TemporaryDirectory() as folder:
            root = Path(folder)
            install(root, "core")
            text = (root / ".agents/skills/ship-a-change/SKILL.md").read_text()
        reporting = text.split("## Reporting\n")[1]
        for field in ("Logs:", "gate.json", "--report-only"):
            with self.subTest(field=field):
                self.assertIn(field, text)
        fields = "head clean steps staged PASS REPORT FAIL UNKNOWN SKIP DEFER"
        for field in fields.split():
            with self.subTest(field=field):
                self.assertRegex(reporting, rf"\b{field}\b")


class PassingFinding(unittest.TestCase):
    def test_pass_can_have_a_finding(self):
        folder = TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        root = Path(folder.name).resolve()
        prepare(root, style_options="report_only = false\n")
        output = run(root, HARNESS, "verify", "fast", "--step", "style")
        self.assertIn("1 findings on rows that do not gate", output)
        self.assertIn("style: notice", output)
        self.assertIn("1 passed, 0 failed", output)
        log = Path(output.split(" skipped. Logs: ")[1].splitlines()[0])
        gate = json.loads((log / "gate.json").read_bytes())
        self.assertTrue(gate["lines"][0].startswith("PASS      style:"))
        self.assertIn("1 findings on rows that do not gate", gate["lines"][0])
        self.assertEqual(gate["steps"], ["style"])
        self.assertEqual(len(gate["lines"]), 2)
        self.assertIn(gate["lines"][-1], output.splitlines())


class GateReports(unittest.TestCase):
    def setUp(self):
        folder = TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name).resolve()
        prepare(self.root)

    def verify(self, *flags, expected=0):
        folder = self.root / ".artifacts/verify"
        before = set(folder.glob("*/gate.json"))
        head = run(self.root, "git", "rev-parse", "HEAD").strip()
        clean = not run(self.root, "git", "status", "--porcelain")
        output = run(self.root, HARNESS, "verify", "fast", *flags, expected=expected)
        (summary,) = [
            line for line in output.splitlines() if " skipped. Logs: " in line
        ]
        path = Path(summary.split(" skipped. Logs: ")[1]) / "gate.json"
        self.assertEqual(set(folder.glob("*/gate.json")) - before, {path})
        gate = json.loads(path.read_bytes())
        self.assertEqual(gate["lines"][-1], summary)
        self.assertEqual(gate["tier"], "fast")
        self.assertEqual(gate["head"], head)
        self.assertIs(type(gate["code"]), int)
        self.assertEqual(gate["code"], expected)
        self.assertIs(gate["clean"], clean)
        self.assertIs(gate["staged"], "--staged" in flags)
        steps = list(flags[1:]) if "--step" in flags else []
        self.assertEqual(gate["steps"], steps)
        if steps:
            self.assertEqual(len(gate["lines"]), 2)
        else:
            self.check_tier(gate["lines"], expected)
        if not steps or steps == ["style"]:
            findings = [
                row for row in gate["lines"] if row.startswith("REPORT    style:")
            ]
            self.assertEqual(len(findings), 1)
            self.assertTrue(findings[0].startswith("REPORT    style: 1 findings,"))
        return gate

    def check_tier(self, lines, code):
        rows = [line.partition(":")[0] for line in lines[:-1] if line[:1].isupper()]
        self.assertEqual(
            rows,
            [
                "PASS      agents-md",
                "PASS      links",
                "SKIP      generated-drift",
                "FAIL      unit" if code else "PASS      unit",
                "REPORT    style",
                "SKIP      build",
                "DEFER     audit",
            ],
        )
        self.assertIn(
            "SKIP      generated-drift: no harness/policy.toml, so harness sync is not set up",
            lines,
        )
        if code:
            self.assertTrue(
                any(
                    line.startswith(
                        "unit: the program exited with 1 and printed nothing;"
                    )
                    for line in lines
                )
            )
        self.assertIn("SKIP      build: no changed path matches", lines)
        self.assertIn("DEFER     audit: runs with --ci", lines)
        self.assertEqual(
            lines[-1].split(". Logs: ")[0],
            f"{4 - code} passed, {code} failed, 0 unknown, 1 deferred, 2 skipped",
        )

    def test_report_only_does_not_replace_a_gate(self):
        self.verify()
        paths = self.root / ".artifacts/verify"
        before = {p: p.read_bytes() for p in paths.glob("*/gate.json")}
        output = run(self.root, HARNESS, "verify", "fast", "--report-only")
        self.assertIn("REPORT", output)
        self.assertEqual({p: p.read_bytes() for p in paths.glob("*/gate.json")}, before)

    def test_same_total_different_results(self):
        passed = self.verify("--step", "unit")
        reported = self.verify("--step", "style")
        self.assertTrue(passed["lines"][0].startswith("PASS      unit:"))
        for gate in (passed, reported):
            self.assertEqual(
                gate["lines"][-1].split(". Logs: ")[0],
                "1 passed, 0 failed, 0 unknown, 0 deferred, 0 skipped",
            )

    def test_only_the_clean_complete_run_describes_the_commit(self):
        old = self.verify()
        self.assertTrue(old["clean"])
        marker = self.root / "broken"
        marker.write_text("fault\n")
        run(self.root, "git", "add", "--", marker.name)
        staged = self.verify("--staged", expected=1)
        self.assertFalse(staged["clean"])
        self.assertTrue(staged["staged"])
        self.assertEqual(staged["head"], old["head"])
        commit(self.root, "test: plant a failure")
        failed = self.verify(expected=1)
        self.assertNotEqual(failed["head"], old["head"])
        self.assertTrue(failed["clean"])
        self.assertFalse(failed["staged"])
        self.assertEqual(failed["steps"], [])
        self.assertIn("FAIL      unit: 1 failing findings", failed["lines"])
        retry = self.verify("--step", "style")
        self.assertEqual(retry["head"], failed["head"])
        self.assertTrue(retry["clean"])
        self.assertEqual(retry["steps"], ["style"])
        marker.unlink()
        local = self.verify()
        self.assertFalse(local["clean"])
        self.assertEqual(local["head"], failed["head"])
        self.assertTrue(
            any(row.startswith("PASS      unit:") for row in local["lines"])
        )
        run(self.root, "git", "add", "--", marker.name)
        commit(self.root, "test: remove the fault")
        repair = self.verify()
        self.assertTrue(repair["clean"])
        self.assertNotEqual(repair["head"], failed["head"])


if __name__ == "__main__":
    unittest.main()
