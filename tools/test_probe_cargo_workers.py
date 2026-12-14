"""Check placement and evidence in the optional Cargo scheduling experiment."""

from contextlib import redirect_stderr, redirect_stdout
import io
import json
from pathlib import Path
import subprocess
import unittest
from unittest.mock import patch

if __package__:
    from . import probe_cargo_workers as probe
else:
    import probe_cargo_workers as probe


class Workers(unittest.TestCase):
    def test_fill_each_worker_once_per_package(self):
        for sizes in [(1, 23), (7, 8, 5, 4), (24,), (6, 6, 6, 6)]:
            keys = {f"p{i}-{j}": i for i, size in enumerate(sizes) for j in range(size)}
            buckets = probe.pack(keys, 4)
            self.assertEqual(list(map(len, buckets)), [6] * 4)
            self.assertEqual(sorted(sum(buckets, [])), sorted(keys))
            if sizes == (6, 6, 6, 6):
                self.assertTrue(all(len({keys[p] for p in bucket}) == 1 for bucket in buckets))

    def test_demand_the_requested_target_and_build_result(self):
        artifact = {"reason": "compiler-artifact", "target": {"name": "app0", "kind": ["lib"]},
                    "manifest_path": "/trial/app0/Cargo.toml", "fresh": False}
        done = {"reason": "build-finished", "success": True}
        self.read(0, [artifact, done], None)
        for events in ([done], [artifact], [done, artifact], [artifact, done, done],
                       [dict(artifact, manifest_path="/trial/app1/Cargo.toml"), done],
                       [dict(artifact, target={"name": "app1", "kind": ["lib"]}), done],
                       [artifact, dict(done, success=1)]):
            with self.subTest(events=events), self.assertRaises(ValueError):
                self.read(0, events, None)

    def test_unrelated_errors_cannot_confirm_a_fault(self):
        error = {"reason": "compiler-message", "target": {"name": "app0", "kind": ["lib"]},
                 "manifest_path": "/trial/app0/Cargo.toml",
                 "message": {"level": "error", "code": {"code": "E0308"}}}
        done = {"reason": "build-finished", "success": False}
        self.read(101, [error, done], "E0308")
        for code, events in [(0, [error, done]), (101, [done]), (-9, [error, done]),
                             (101, [error, dict(error, manifest_path="/trial/dependency/Cargo.toml"), done]),
                             (101, [dict(error, message={"level": "error", "code": None}), done]),
                             (101, [dict(error, message={"level": "error", "code": {"code": "E0425"}}), done])]:
            with self.subTest(events=events, code=code), self.assertRaises(ValueError):
                self.read(code, events, "E0308")

    script = {"reason": "build-script-executed", "out_dir": "/tmp/worker/build/out"}

    def test_require_the_transitive_features_on_both_libraries(self):
        support, relay = self.dependencies()
        for inputs in ([support], [relay], [support, relay, relay],
                       [dict(support, features=[]), relay], [support, dict(relay, features=["audit"])]):
            with self.subTest(inputs=inputs), self.assertRaises(ValueError):
                self.read_outputs([self.script, *inputs])

    def test_reject_outputs_in_a_different_worker(self):
        support, relay = self.dependencies()
        self.read_outputs([self.script, support, relay])
        for path in ("/tmp/shared/a", "/tmp/worker2/a", "/tmp/worker/../elsewhere/a"):
            with self.subTest(path=path), self.assertRaises(ValueError):
                self.read_outputs([self.script, dict(support, filenames=[path]), relay])

    def test_require_build_script_output_in_this_worker(self):
        support, relay = self.dependencies()
        script = self.script
        self.read_outputs([script, support, relay])
        for path in ("/tmp/shared/out", "/tmp/worker", "/tmp/worker/../worker2"):
            with self.subTest(path=path), self.assertRaises(ValueError):
                self.read_outputs([dict(script, out_dir=path), support, relay])
        with self.assertRaises(ValueError):
            self.read_outputs([support, relay])

    def test_suppress_partial_table_on_last_phase_error(self):
        out, err = io.StringIO(), io.StringIO()
        failure = subprocess.TimeoutExpired("private path", 30)
        with (patch("sys.argv", ["probe"]), patch.object(probe, "call"),
              patch.object(probe, "measure", side_effect=[()] * 8 + [failure]) as measure,
              redirect_stdout(out), redirect_stderr(err)):
            self.assertEqual(probe.main(), 2)
        self.assertEqual(measure.call_count, 9)
        self.assertEqual(out.getvalue(), "")
        self.assertIn("incomplete trial", err.getvalue())
        self.assertNotIn("private path", err.getvalue())

    def dependencies(self):
        return [{"reason": "compiler-artifact", "target": {"name": name, "kind": ["lib"]},
                 "features": ["active"], "filenames": [f"/tmp/worker/{name}"]}
                for name in ("support", "relay")]

    def read_outputs(self, events):
        probe.check_outputs(events, Path("/tmp/worker"), ("active",))

    def read(self, status, events, fault):
        data = b"\n".join(json.dumps(row).encode() for row in events)
        result = subprocess.CompletedProcess(["cargo"], status, data, None)
        probe.validate(result, Path("/trial"), "app0", fault)
