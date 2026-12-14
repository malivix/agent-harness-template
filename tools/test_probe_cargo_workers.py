"""Check placement and evidence in the optional Cargo scheduling experiment."""

import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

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

    def test_dependency_must_come_from_the_fixture(self):
        app = {"reason": "compiler-artifact", "target": {"name": "app0", "kind": ["lib"]},
               "manifest_path": "/trial/app0/Cargo.toml"}
        done = {"reason": "build-finished", "success": True}
        for dep in self.dependencies():
            path = "/trial/" + dep["target"]["name"] + "/Cargo.toml"
            self.read(0, [dict(dep, manifest_path=path), app, done], None)
            with self.assertRaises(ValueError):
                self.read(0, [dict(dep, manifest_path="/other" + path), app, done], None)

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

    script = {"reason": "build-script-executed", "package_id": "support-id", "out_dir": "/tmp/worker/build/out"}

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

    def test_reject_another_packages_build_script(self):
        with self.assertRaises(ValueError):
            self.read_outputs([dict(self.script, package_id="relay-id"), *self.dependencies()])

    def test_disk_total_must_match_the_measured_directory(self):
        target = Path("/tmp/one worker")
        self.assertEqual(probe.disk_kib(b"4\t/tmp/one worker\n", target), 4)
        for data in (b"-4 /tmp/one worker", b"4 /tmp/other", b"4 /tmp/one worker\n8 /tmp/other"):
            with self.subTest(data=data), self.assertRaises(ValueError):
                probe.disk_kib(data, target)

    def test_suppress_partial_table_on_last_phase_error(self):
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            command = folder / "du"
            command.write_text("""#!/bin/sh
set -eu
file=${0%/*}/calls
echo x >> "$file"
if [ "$(wc -l < "$file")" -eq 9 ]; then
    echo "private path" >&2
    exit 7
fi
PATH=${PATH#*:}
exec du "$@"
""")
            command.chmod(0o700)
            env = dict(os.environ, PATH=work + os.pathsep + os.environ["PATH"])
            env.setdefault("RUSTUP_HOME", str(Path.home() / ".rustup"))
            result = subprocess.run([sys.executable, "-I", "-B", probe.__file__],
                                    env=env, capture_output=True, timeout=120)
            self.assertEqual((folder / "calls").read_text().splitlines(), ["x"] * 9)
            self.assertEqual(result.returncode, 2)
            self.assertEqual(result.stdout, b"")
            self.assertIn(b"incomplete trial", result.stderr)
            self.assertNotIn(b"private path", result.stderr)

    def dependencies(self):
        return [{"reason": "compiler-artifact", "target": {"name": name, "kind": ["lib"]},
                 "package_id": name + "-id", "features": ["active"], "filenames": [f"/tmp/worker/{name}"]}
                for name in ("support", "relay")]

    def read_outputs(self, events):
        probe.check_outputs(events, Path("/tmp/worker"), ("active",))

    def read(self, status, events, fault):
        data = b"\n".join(json.dumps(row).encode() for row in events)
        result = subprocess.CompletedProcess(["cargo"], status, data, None)
        probe.validate(result, Path("/trial"), "app0", fault)
