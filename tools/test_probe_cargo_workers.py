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

    def test_one_batched_call_names_each_package_once(self):
        for step, extra in (("check", "--keep-going"), ("test", "--no-fail-fast")):
            single = probe.cargo_args(step, ["app0"])
            batch = probe.cargo_args(step, ["app0", "app1", "app2"])
            self.assertEqual(single[:2], ["cargo", step])
            self.assertIn(extra, single)
            self.assertEqual(batch[len(single) - 2:], ["-p", "app0", "-p", "app1", "-p", "app2"])
            self.assertEqual(batch[:len(single) - 2], single[:-2])

    def test_blame_the_package_that_owns_each_check_error(self):
        def row(reason, name, **more):
            return dict({"reason": reason, "target": {"name": name, "kind": ["lib"]},
                         "manifest_path": f"/trial/{name}/Cargo.toml"}, **more)
        events = [row("compiler-artifact", "support", fresh=True, features=["active", "audit"]),
                  row("compiler-artifact", "app1", fresh=False, features=[]),
                  row("compiler-message", "app2", message={"level": "error", "code": {"code": "E0425"}}),
                  row("compiler-message", "app2", message={"level": "error", "code": None}),
                  row("compiler-message", "app1", message={"level": "warning", "code": None}),
                  {"reason": "build-finished", "success": False}]
        data = b"\n".join(json.dumps(event).encode() for event in events)
        result = subprocess.CompletedProcess(["cargo"], 101, data, None)
        self.assertEqual(probe.blamed("check", result, Path("/trial")),
                         ({"app2": ["E0425"]}, {"app1"}, {("active", "audit")}))
        outside = json.dumps(row("compiler-message", "app2", manifest_path="/other/app2/Cargo.toml",
                                 message={"level": "error", "code": {"code": "E0425"}})).encode()
        with self.assertRaises(ValueError):
            probe.blamed("check", subprocess.CompletedProcess(["cargo"], 101, outside, None), Path("/trial"))

    def test_blame_the_package_that_cargo_test_names(self):
        text = (b"   Compiling app3 v0.1.0 (/trial/app3)\n    Finished `test` profile\n"
                b"     Running unittests src/lib.rs (target/debug/deps/app0-1)\n"
                b"error: 1 target failed:\n    `-p app3 --lib`\n")
        result = subprocess.CompletedProcess(["cargo"], 101, None, text)
        self.assertEqual(probe.blamed("test", result, Path("/trial")), ({"app3": ["test"]}, {"app3"}, set()))

    def test_summary_pairs_each_repetition_and_counts_right_reports(self):
        def row(rep, mode, ms, faults):
            return {"rep": rep, "step": "check", "scenario": "fault", "mode": mode, "ms": ms,
                    "faults": faults, "planted": {"app2": ["E0425"]}}
        rows = [row(0, "serial", 1000, {"app2": ["E0425"]}), row(0, "batched", 100, {"app2": ["E0425"]}),
                row(1, "serial", 2000, {"app2": ["E0425"]}), row(1, "batched", 1000, {}),
                row(2, "serial", 3000, {"app2": ["E0425"]}), {**row(2, "batched", None, {}), "timeout": True}]
        self.assertEqual(probe.summarize(rows), [
            {"step": "check", "scenario": "fault", "mode": "serial", "n": 3, "median_ms": 2000,
             "min_ms": 1000, "max_ms": 3000, "right": 3, "saving_pct": None},
            {"step": "check", "scenario": "fault", "mode": "batched", "n": 2, "median_ms": 550,
             "min_ms": 100, "max_ms": 1000, "right": 1, "saving_pct": 70}])

    def test_batched_trial_shows_the_fault_and_the_feature_union(self):
        env = dict(os.environ)
        env.setdefault("RUSTUP_HOME", str(Path.home() / ".rustup"))
        result = subprocess.run([sys.executable, "-I", "-B", probe.__file__, "--batched", "1", "--packages", "3"],
                                env=env, capture_output=True, timeout=300)
        self.assertEqual(result.returncode, 0, result.stderr)
        rows = [json.loads(line) for line in result.stdout.splitlines()]
        cells = {(row["step"], row["scenario"], row["mode"]): row for row in rows if "rep" in row}
        self.assertEqual(len(cells), 18)
        for (step, scenario, mode), row in cells.items():
            with self.subTest(step=step, scenario=scenario, mode=mode):
                self.assertEqual(row["calls"], 1 if mode == "batched" else 3)
                if scenario != "unify":
                    self.assertEqual(row["faults"], row["planted"])
                if scenario == "warm":
                    self.assertEqual(row["built"], [])
        serial, batch = (cells["check", "unify", mode] for mode in ("serial", "batched"))
        self.assertEqual(serial["faults"], serial["planted"])
        self.assertEqual(batch["faults"], {})
        self.assertEqual((serial["features"], batch["features"]), ([[], ["active"]], [["active"]]))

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
