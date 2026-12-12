"""Plant incorrect results in the long test log trial."""

from pathlib import Path
import json
from tempfile import TemporaryDirectory
import unittest

if __package__:
    from . import probe_build
else:
    import probe_build


REASON = "The command exited with zero. The test summary reports # fail 1"


class LogTrialTest(unittest.TestCase):
    def setUp(self):
        work = TemporaryDirectory()
        self.addCleanup(work.cleanup)
        self.folder = Path(work.name)
        (self.folder / "quality").mkdir()
        self.output = b"# pass 99\n# fail 1\n"
        (self.folder / "quick.stdout").write_bytes(self.output)

    def records(self, code, label, state, count, findings):
        gate = {"tier": "fast", "code": code, "lines": [label + "      quick: result"]}
        quality = {"step": "quick", "state": state, "examined": count,
                   "findings": findings}
        (self.folder / "gate.json").write_text(json.dumps(gate))
        (self.folder / "quality/quick.json").write_text(json.dumps(quality))

    def verify(self, code=1, label="FAIL", state="fail", count=100, finding=REASON):
        self.records(code, label, state, count, [{"message": finding}] if finding else [])
        probe_build.check_result(self.folder, 1, self.output, 100, "# fail 1")

    def test_require_the_summary_as_the_cause(self):
        self.verify()
        for reason in ("", "the program exited with 1", "test failure", "# fail 10"):
            with self.subTest(reason=reason), self.assertRaises(ValueError):
                self.verify(finding=reason)

    def test_all_records_must_agree(self):
        for change in ({"code": 0}, {"label": "PASS"}, {"label": "UNKNOWN"},
                       {"state": "ok"}, {"count": 99}):
            with self.subTest(change=change), self.assertRaises(ValueError):
                self.verify(**change)

    def test_json_booleans_and_fractions_are_not_integer_evidence(self):
        for change in ({"code": True}, {"count": 100.0}):
            with self.subTest(change=change), self.assertRaises(ValueError):
                self.verify(**change)

    def test_control_cannot_contain_a_finding(self):
        clean = b"# pass 100\n# fail 0\n"
        (self.folder / "quick.stdout").write_bytes(clean)
        self.records(0, "PASS", "ok", 100, [])
        probe_build.check_result(self.folder, 0, clean, 100, None)
        for findings in ([{"message": REASON}], {}, ""):
            with self.subTest(findings=findings), self.assertRaises(ValueError):
                self.records(0, "PASS", "ok", 100, findings)
                probe_build.check_result(self.folder, 0, clean, 100, None)

    def test_truncated_output_cannot_confirm_the_cause(self):
        (self.folder / "quick.stdout").write_bytes(b"# pass 99\n")
        with self.assertRaises(ValueError):
            self.verify()


class CompilerTrialTest(unittest.TestCase):
    def test_validate_the_library_and_binary_before_reporting_a_level(self):
        library = "Running `/bin/rustc --crate-name harness_runner -C opt-level=1`"
        binary = "Running `/bin/rustc --crate-name harness -C opt-level=1`"
        probe_build.check_level(library + "\n" + binary, 1)
        for extra in (" -Copt-level=3", " --codegen opt-level=3", " -O",
                      " -Copt_level=0", " --codegen opt_level=0", " --codegen=opt_level=0"):
            for name in ("harness", "harness_runner"):
                with self.subTest(extra=extra, name=name), self.assertRaises(ValueError):
                    text = library + "\n" + binary
                    probe_build.check_level(text.replace(name + " -C opt-level=1",
                                                         name + " -C opt-level=1" + extra), 1)
        with self.assertRaises(ValueError):
            probe_build.check_level(library, 1)


if __name__ == "__main__":
    unittest.main()
