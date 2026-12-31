"""Report only the files a trusted build service can account for."""

import json
import tempfile
import unittest
from pathlib import Path

if __package__:
    from . import build_inputs as inputs
else:
    import build_inputs as inputs

HEAD = "a" * 40
BASE = "b" * 40


class Inputs(unittest.TestCase):
    def test_only_project_reads_count(self):
        actual = inputs.reads(["src/main", "version.txt", "src/main"])
        self.assertEqual(actual, {"kind": "reads", "used": ["src/main", "version.txt"]})
        for path in [
            "",
            "/tmp/file",
            "../file",
            "a//b",
            "a/.",
            "a\\b",
            "a\nb",
            "x" * 513,
        ]:
            with self.assertRaises(ValueError):
                inputs.reads([path])

    def test_omissions_compare_contents_and_diagnostics(self):
        def build(removed):
            if removed == "config":
                raise inputs.Missing("config")
            return b"fewer members" if removed == "version" else b"all members"

        self.assertEqual(
            inputs.omissions(["version", "config", "other"], build),
            {"kind": "omission", "used": ["config", "version"], "unchanged": ["other"]},
        )

    def test_unstable_or_ambiguous_results_cannot_prove_a_read(self):
        for sequence in [[b"a", b"b"], [b"a", b"a", b"x", b"y"], [b"a", b"a", None]]:
            with self.assertRaises(ValueError):
                inputs.omissions(["x"], lambda _, sequence=sequence: sequence.pop(0))

        def ambiguous(removed):
            if removed:
                raise inputs.Missing("other")
            return b"stable"

        with self.assertRaises(ValueError):
            inputs.omissions(["x"], ambiguous)

    def test_a_failed_rerun_cannot_reuse_a_complete_report(self):
        def batch():
            for revision in (HEAD, BASE):
                yield inputs.Step(revision, "bundle", ["pack", "v1"], inputs.reads([]))

        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            inputs.export(root, HEAD, [BASE], batch)
            data = json.loads((root / "inputs.json").read_bytes())
            self.assertEqual(len(data["checks"]), 2)
            for checks in [
                [],
                list(batch()) * 2,
                [inputs.Step(HEAD, "bad/path", ["pack"], inputs.reads([]))],
                [
                    inputs.Step(
                        HEAD, "pack", ["pack"], {"kind": "reads", "used": ["../x"]}
                    )
                ],
            ]:
                with self.assertRaises(ValueError):
                    inputs.export(root, HEAD, [BASE], lambda checks=checks: checks)
                self.assertTrue((root / "inputs.pending").is_dir())

    def test_revision_order_matches_the_runner(self):
        for bases in [["c" * 40, BASE], {"c" * 40: b"", BASE: b""}]:

            def build(bases=bases):
                for rev in [HEAD, *bases]:
                    yield inputs.Step(rev, "pack", ["zip"], inputs.reads([]))

            with tempfile.TemporaryDirectory() as tmp:
                inputs.export(Path(tmp), HEAD, bases, build)
                record = json.loads((Path(tmp) / "inputs.json").read_bytes())
                self.assertEqual(record["bases"], sorted(bases))
