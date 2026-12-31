"""The trusted driver must account for every compiler job, including omissions."""

import json
import tempfile
import unittest
from pathlib import Path

if __package__:
    from . import target_builds as target
else:
    import target_builds as target

HEAD = "a" * 40
BASE = "b" * 40
RULE = b"""[[build_target]]
manifest='Cargo.toml'
target='aarch64-apple-darwin'
options=['trace','fast']
[[build_target]]
manifest='lib/go.mod'
target='linux-arm64'
options=['fast']
"""


class Matrix(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.seen = []

    def compile(self, job):
        self.seen.append(job)
        if job.target == "linux-arm64":
            return target.Result("go", "1.27.5", ["trimpath"], "unavailable")
        failed = job.revision == HEAD and job.options == ("fast",)
        return target.Result(
            "rustc", "1.100.0", ["release"], "failed" if failed else "passed"
        )

    def test_exact_combinations_only_once(self):
        target.export(self.root, HEAD, {BASE: RULE}, self.compile)
        self.assertEqual(len(set(self.seen)), 12)
        data = json.loads((self.root / "targets.json").read_bytes())
        self.assertEqual(len(data["checks"]), 12)
        self.assertEqual(sum(r["outcome"] == "failed" for r in data["checks"]), 1)
        self.assertEqual(sum(r["outcome"] == "unavailable" for r in data["checks"]), 4)
        self.assertEqual(
            {j.options for j in self.seen if j.target == "linux-arm64"}, {(), ("fast",)}
        )
        self.assertNotIn("trimpath", str(data))

    def test_only_shared_pairs_run(self):
        other = RULE.replace(b"'trace','fast'", b"'fast'")
        target.export(self.root, HEAD, {"c" * 40: other, BASE: RULE}, self.compile)
        data = json.loads((self.root / "targets.json").read_bytes())
        self.assertEqual(data["bases"], [BASE, "c" * 40])
        self.assertTrue(all(j.options in ((), ("fast",)) for j in self.seen))

    def test_no_partial_success_after_interruption(self):
        def stop(_job):
            raise KeyboardInterrupt

        target.export(self.root, HEAD, {BASE: RULE}, self.compile)
        with self.assertRaises(KeyboardInterrupt):
            target.export(self.root, HEAD, {BASE: RULE}, stop)
        self.assertTrue((self.root / "targets.pending").exists())
        target.export(self.root, HEAD, {BASE: RULE}, self.compile)
        self.assertFalse((self.root / "targets.pending").exists())

    def test_a_bad_declaration_never_starts_a_build(self):
        for bad in [
            RULE.replace(b"lib/", b"../").replace(b"Cargo", b"-Cargo"),
            RULE + RULE,
            RULE.replace(b"trace", b"fast").replace(b"lib/", b"../"),
            RULE.replace(b"fast", b"--flag"),
        ]:
            with self.assertRaises(ValueError):
                target.export(self.root, HEAD, {BASE: bad}, self.compile)
        self.assertFalse(self.seen)

    def test_wrong_compiler_or_completion_state_is_not_a_pass(self):
        for result in [
            target.Result("tsc", "6.0.3", [], "passed"),
            target.Result("rustc", "1.100.0", [], "busy"),
        ]:
            with self.assertRaises(ValueError):
                target.export(self.root, HEAD, {BASE: RULE}, lambda _job, r=result: r)
        self.assertFalse((self.root / "targets.json").exists())

    def test_a_bad_target_never_suppresses_an_unrelated_failure(self):
        for mixed in [
            RULE.replace(b"lib/", b"../"),
            RULE.replace(b"['fast']", b"['fast','fast']"),
            RULE + RULE[RULE.rindex(b"[[build_target]]") :],
            RULE.replace(b"lib/", b"-lib/"),
        ]:
            with self.subTest(mixed=mixed):
                self.seen.clear()
                target.export(
                    self.root, HEAD, {BASE: mixed, "d" * 40: RULE}, self.compile
                )
                self.assertEqual(len(self.seen), 12)
                self.assertTrue(all(j.manifest == "Cargo.toml" for j in self.seen))
                data = json.loads((self.root / "targets.json").read_bytes())
                self.assertEqual(
                    sum(r["outcome"] == "failed" for r in data["checks"]), 1
                )
