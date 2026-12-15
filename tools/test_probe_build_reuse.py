"""Reject unreliable evidence about sharing a CI build."""

import json
import os
import tempfile
import unittest
from argparse import Namespace
from pathlib import Path
from unittest.mock import patch

from tools import probe_build_reuse as trial


class BuildReuse(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.binary = self.root / "harness"
        self.binary.write_bytes(b"expected")
        self.digest = "cea23dd4b87e8b00d19fb9ccaaef93e97353c7353e2070f3baf05aeb3995dff4"

    def test_require_the_whole_revision(self):
        head = "abcd" * 16
        version = f"harness 0.2.2 (build revision {head})"
        trial.check_revision(version, head)
        for actual in [head[:40], head[:-1] + "0", "unknown", head + ")\n" + version]:
            with self.subTest(actual=actual), self.assertRaises(ValueError):
                trial.check_revision(version.replace(head, actual), head)

    def test_same_size_corruption_is_detected(self):
        self.assertEqual(trial.check_copy(self.binary, self.digest), 8)
        self.binary.write_bytes(b"changed!")
        with self.assertRaises(ValueError):
            trial.check_copy(self.binary, self.digest)

    def test_empty_or_linked_file_is_not_evidence(self):
        self.binary.write_bytes(b"")
        with self.assertRaises(ValueError):
            trial.check_copy(self.binary, "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855")
        link = self.root / "copy"
        link.symlink_to(self.binary)
        self.binary.write_bytes(b"expected")
        with self.assertRaises((ValueError, OSError)):
            trial.check_copy(link, self.digest)

    def test_overlap_can_remove_all_wait_savings(self):
        # Both installs start at zero. Full has 25 s of work after its install.
        self.assertEqual(trial.compare(18, 12, 4, 25), (8, -10))
        self.assertEqual(trial.compare(18, 12, 15, 25), (-3, -21))
        self.assertEqual(trial.compare(10, 22, 3, 25), (19, 9))

    def test_reject_incomplete_times(self):
        for value in (0, -1, True, 2.5):
            with self.subTest(value=value), self.assertRaises(ValueError):
                trial.compare(5, 6, value, 2)

    def test_long_fast_job_hides_the_duplicate_install(self):
        self.assertEqual(trial.compare(16, 14, 5, 30, fast_tail=77), (9, 0))

    def test_a_short_digest_fails_the_copy_check(self):
        self.assertRaises(ValueError, trial.check_copy, self.binary, self.digest[:16])

    def test_return_must_come_from_this_attempt(self):
        record = {"run": "42", "attempt": "1", "start_ns": 10}
        env = {"GITHUB_RUN_ID": "42", "GITHUB_RUN_ATTEMPT": "1"}
        self.assertEqual(trial.transfer_ms(record, env, 2_500_010), 2)
        for key in ("GITHUB_RUN_ID", "GITHUB_RUN_ATTEMPT"):
            with self.subTest(key=key), self.assertRaises(ValueError):
                trial.transfer_ms(record, {**env, key: "2"}, 2_500_010)

    def test_impossible_transfer_intervals_fail(self):
        for start, end in [(-1, 5_000_000), (5, 5), (10, 5), (1, 1_000_000_000_000)]:
            with self.subTest(start=start, end=end), self.assertRaises(ValueError):
                env = {"GITHUB_RUN_ID": "42", "GITHUB_RUN_ATTEMPT": "1"}
                trial.transfer_ms({"start_ns": start, "run": "42", "attempt": "1"}, env, end)

    def test_missing_identity_cannot_authorize_a_report(self):
        for run, attempt in [(None, None), ("", "1"), ("42", ""), ("42", "0")]:
            record = {"run": run, "attempt": attempt, "start_ns": 10}
            env = {"GITHUB_RUN_ID": run, "GITHUB_RUN_ATTEMPT": attempt}
            with self.subTest(run=run, attempt=attempt), self.assertRaises(ValueError):
                trial.transfer_ms(record, env, 2_500_010)

    def test_report_rejects_a_changed_download(self):
        record = {"revision": "beef" * 10, "run": "42", "attempt": "1", "start_ns": 10,
                  "fast_sha256": self.digest, "fast": 11, "full": 9}
        (self.root / "record.json").write_text(json.dumps(record))
        self.binary.write_bytes(b"changed!")
        args = Namespace(source=self.root, returned=self.binary, full_tail_ms=0, fast_tail_ms=0)
        env = {"GITHUB_RUN_ID": "42", "GITHUB_RUN_ATTEMPT": "1"}
        with (patch.dict(os.environ, env), patch.object(trial, "monotonic_ns", return_value=2_500_010),
              patch.object(trial.trial, "run_git", return_value=record["revision"])):
            with self.assertRaisesRegex(ValueError, "changed binary"):
                trial.report(args)
