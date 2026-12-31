"""An allowed restart never hides a second-pass file change."""

import json
import tempfile
import unittest
from pathlib import Path

if __package__:
    from . import setup_runs as setup
else:
    import setup_runs as setup

HEAD = "a" * 40
BASE = "b" * 40
IMAGE = "c" * 64


class Setup(unittest.TestCase):
    def test_two_snapshots_of_the_same_job(self):
        calls = []

        def run():
            calls.append(1)
            files = {
                "same": setup.file(b"same", 0o644),
                "tool": setup.file(b"x", 0o644 if len(calls) == 1 else 0o755),
            }
            files["old" if len(calls) == 1 else "new"] = setup.file(b"info", 0o644)
            files["data"] = setup.file(b"a" * len(calls), 0o600)
            return setup.Snapshot(files, ["worker"])

        record = setup.twice(IMAGE, run)
        self.assertEqual(calls, [1, 1])
        self.assertEqual(
            record["changes"],
            [
                "added:new",
                "changed:data",
                "changed:tool",
                "removed:old",
                "restart:worker",
            ],
        )
        self.assertEqual(record["counts"], [4, 4])
        self.assertEqual(record["image_sha256"], IMAGE)

    def test_snapshot_is_taken_before_the_next_pass(self):
        same = {}

        def run():
            same["app"] = setup.file(b"two" if same else b"one", 0o644)
            return setup.Snapshot(same, [])

        self.assertEqual(setup.twice(IMAGE, run)["changes"], ["changed:app"])

    def test_stable_rewrite_and_restart_are_distinct(self):
        def run():
            return setup.Snapshot({"worker": setup.file(b"", 0o644)}, ["worker"])

        self.assertEqual(setup.twice(IMAGE, run)["changes"], ["restart:worker"])

    def test_failed_second_pass_invalidates_a_previous_run(self):
        def ok():
            return setup.Snapshot({}, [])

        def stop():
            raise RuntimeError("interrupted")

        def jobs():
            for revision in [HEAD, BASE]:
                yield setup.Job(revision, "prepare", ["recipe"], IMAGE, ok)

        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            setup.export(folder, HEAD, [BASE], jobs)
            data = json.loads((folder / "setup.json").read_bytes())
            self.assertEqual(len(data["checks"]), 2)
            for order in [[stop], [ok, stop]]:

                def changes(order=order):
                    yield setup.Job(
                        HEAD, "prepare", ["recipe"], IMAGE, lambda: order.pop(0)()
                    )

                with self.assertRaises(RuntimeError):
                    setup.export(folder, HEAD, [BASE], changes)
                self.assertTrue((folder / "setup.pending").is_dir())

    def test_partial_or_ambiguous_evidence_is_rejected(self):
        for name in ["../file", "/tmp/name", "x:worker", ".", "a//b", "a\\b"]:
            with self.assertRaises(ValueError):
                setup.twice(
                    IMAGE,
                    lambda name=name: setup.Snapshot(
                        {name: setup.file(b"", 0o644)}, []
                    ),
                )
        for bad in [
            None,
            setup.Snapshot({"x": None}, []),
            setup.Snapshot({}, ["bad/path"]),
            setup.Snapshot({}, ["a", "a"]),
        ]:
            with self.assertRaises(ValueError):
                setup.twice(IMAGE, lambda bad=bad: bad)

    def test_file_cannot_also_be_a_directory_in_the_same_pass(self):
        value = setup.file(b"x", 0o644)
        with self.assertRaises(ValueError):
            setup.twice(
                IMAGE, lambda: setup.Snapshot({"cfg": value, "cfg/sub/app": value}, [])
            )
        states = [{"cfg": value}, {"cfg/child": value}]
        out = setup.twice(IMAGE, lambda: setup.Snapshot(states.pop(0), []))
        self.assertEqual(out["changes"], ["added:cfg/child", "removed:cfg"])

    def test_settings_must_match_after_each_pass(self):
        for updates in [["old", "new"], ["new", "old"]]:
            settings = ["old"]

            def run(settings=settings, updates=updates):
                settings[0] = updates.pop(0)
                return setup.Snapshot({}, [])

            job = setup.Job(HEAD, "install", settings, IMAGE, run)
            with tempfile.TemporaryDirectory() as work, self.assertRaises(ValueError):
                setup.export(Path(work), HEAD, [BASE], lambda job=job: [job])
