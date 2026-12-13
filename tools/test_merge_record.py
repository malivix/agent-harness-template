"""Exercise the optional local record across a simulated squash merge."""

import json
import os
import subprocess
import sys
import unittest
from contextlib import redirect_stdout
from copy import deepcopy
from hashlib import sha256
from io import StringIO
from pathlib import Path
from tempfile import TemporaryDirectory

if __package__:
    from . import probe_merge
    from .test_probe_merge import BASE, HEAD, JOB, PR, RUN
else:
    import probe_merge
    from test_probe_merge import BASE, HEAD, JOB, PR, RUN


PREVIEW, MERGE, TREE = ("c" * 64, "d" * 64, "e" * 64)
HISTORY = f"actions/workflows/ci.yml/runs?head_sha={HEAD}&per_page=100"


def commit(sha, *parents):
    return {"sha": sha, "parents": [{"sha": p} for p in parents], "tree": {"sha": TREE}}


class MergeRecordTest(unittest.TestCase):
    def setUp(self):
        folder = TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.file = Path(folder.name) / "link.json"
        self.pr = deepcopy(dict(PR, merge_commit_sha=PREVIEW, body="private detail"))
        self.pr["base"]["ref"] = "main"
        for side in ("base", "head"):
            self.pr[side]["repo"]["id"] = 101
        self.run = deepcopy(dict(RUN, run_number=12, run_started_at="2026-01-01T09:50:00Z",
                                 pull_requests=[self.pr]))
        self.job = dict(JOB, id=95)
        self.history = {"total_count": 1, "workflow_runs": [deepcopy(self.run)]}
        self.api = {"pulls/7": self.pr, "actions/runs/42": self.run, HISTORY: self.history,
                    "actions/runs/42/jobs?per_page=100": {"total_count": 1, "jobs": [self.job]},
                    "git/commits/" + PREVIEW: commit(PREVIEW, BASE, HEAD),
                    "git/commits/" + MERGE: commit(MERGE, BASE)}

    def invoke(self, mode, code, message, reviewed=True, head=HEAD):
        args = ["7", "42", mode, str(self.file)]
        if reviewed:
            args += ["--reviewed", BASE, head]
        return self.run_probe(args, code, message)

    def run_probe(self, args, code, message):
        output = StringIO()
        with redirect_stdout(output):
            value = probe_merge.main(args, self.api.__getitem__)
        self.assertEqual(value, code, output.getvalue())
        self.assertIn(message, output.getvalue())
        return output.getvalue()

    def merge(self):
        self.pr.update(state="closed", merge_commit_sha=MERGE, merged_at="2026-01-01T10:00:02Z")
        self.run["pull_requests"] = []

    def handoff(self):
        self.invoke("--save", 0, "saved")
        digest = sha256(self.file.read_bytes()).hexdigest()
        self.file.unlink()
        self.merge()
        self.history["workflow_runs"][0]["pull_requests"] = []
        return digest

    def check_digest(self, digest, code, message):
        args = ["7", "42", "--check-digest", digest]
        if self.pr["merged_at"] is None:
            args += ["--reviewed", BASE, HEAD]
        output = self.run_probe(args, code, message)
        self.assertNotIn("private", output)
        if code:
            self.assertNotIn("tree matches", output)

    def test_save_prints_the_digest_of_the_original_bytes_once(self):
        output = self.invoke("--save", 0, "saved")
        digest = sha256(self.file.read_bytes()).hexdigest()
        self.assertEqual(output.splitlines()[-1], f"Record SHA-256 {digest}")
        self.assertEqual(output.count(digest), 1)
        self.assertNotIn("org/project", output)

    def test_handoff_after_both_pr_links_disappear(self):
        self.check_digest(self.handoff(), 0, "tree matches")
        self.assertFalse(self.file.exists())

    def test_handoff_matches_the_preexisting_record_format(self):
        # SHA-256 of the bytes saved for this fixture by the probe at ddfb9c4.
        self.merge()
        self.check_digest("37307c7133c48a587a23887d9d1c0d5efb7d4a274b6770bf26bb728f52cf299f", 0, "tree matches")

    def test_digest_requires_a_completed_merge(self):
        self.invoke("--save", 0, "saved")
        self.check_digest(sha256(self.file.read_bytes()).hexdigest(), 1, "merged")

    def test_digest_is_checked_even_if_live_links_still_match(self):
        digest = self.handoff()
        self.run["pull_requests"] = [self.pr]
        self.history["workflow_runs"][0]["pull_requests"] = [self.pr]
        changed = ("0" if digest[0] != "0" else "1") + digest[1:]
        self.check_digest(changed, 1, "(record-digest)\nhelp: ")

    def test_reject_bad_digest_before_reading_github(self):
        self.api.clear()
        for value in ("", "a" * 40, "a" * 63, "a" * 65, "private", "A" * 64):
            with self.subTest(value=value):
                self.check_digest(value, 1, "record-format")

    def test_handoff_retains_the_original_job(self):
        digest = self.handoff()
        self.job["id"] += 1
        self.check_digest(digest, 1, "record-digest")

    def test_handoff_retains_the_preview_tree(self):
        digest = self.handoff()
        self.api["git/commits/" + MERGE]["tree"]["sha"] = HEAD
        self.check_digest(digest, 1, "record-digest")

    def test_handoff_never_overrides_a_conflicting_link(self):
        digest = self.handoff()
        self.run["pull_requests"] = [dict(self.pr, number=8)]
        self.check_digest(digest, 1, "pr-link-conflict")

    def test_handoff_cannot_hide_newer_evidence(self):
        digest = self.handoff()
        self.history["workflow_runs"][0]["run_attempt"] += 1
        self.check_digest(digest, 1, "attempt changed")

    def test_saved_records_reject_reused_repository_names(self):
        self.invoke("--save", 0, "saved")
        self.merge()
        listed = self.history["workflow_runs"][0]
        listed["pull_requests"] = []
        for record in (self.run, listed):
            for key in ("repository", "head_repository"):
                saved = record[key]
                for value in (102, 101.0, None):
                    with self.subTest(key=key, value=value):
                        record[key] = dict(saved, id=value)
                        self.invoke("--check", 1, "Different run")
                record[key] = saved

    def test_conflicting_job_numbers_cannot_hide_behind_the_last_field(self):
        self.invoke("--save", 0, "saved")
        self.merge()
        data = self.file.read_bytes()
        self.file.write_bytes(data.replace(b"{", b'{"job": 150,', 1))
        self.invoke("--check", 1, "(record-duplicate)")

    def test_no_partial_success_on_deep_record(self):
        self.invoke("--save", 0, "saved")
        self.merge()
        self.file.write_bytes(b"[" * 2000 + b"0" + b"]" * 2000)
        self.invoke("--check", 1, "(record-json)")

    def test_check_file_limit_includes_the_last_byte(self):
        self.invoke("--save", 0, "saved")
        self.merge()
        data = self.file.read_bytes().ljust(64 * 1024)
        self.file.write_bytes(data)
        self.invoke("--check", 0, "tree matches")
        self.file.write_bytes(data + b" ")
        self.invoke("--check", 1, "(record-size)")

    def test_invalid_file_type_does_not_block_the_reader(self):
        self.merge()
        self.file = Path(os.devnull)
        self.invoke("--check", 1, "(record-file)")

    def test_file_check_never_waits_for_a_pipe_writer(self):
        if hasattr(os, "mkfifo"):
            os.mkfifo(self.file)
        else:
            self.file = Path(os.devnull)
        program = """
import sys
import probe_merge
try:
    probe_merge.verify_record(sys.argv[1], {})
except probe_merge.RecordError as error:
    print(error)
"""
        result = subprocess.run(
            [sys.executable, "-B", "-c", program, self.file],
            cwd=Path(__file__).parent, capture_output=True, text=True, timeout=3,
        )
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("(record-file)", result.stdout)

    def test_save_cannot_publish_a_record_too_large_to_verify(self):
        name = "x" * (64 * 1024)
        for obj in (self.pr, self.run["pull_requests"][0], self.history["workflow_runs"][0]["pull_requests"][0]):
            obj["base"]["ref"] = name
        self.invoke("--save", 1, "(record-size)")
        self.assertFalse(self.file.exists())

    def test_squash_keeps_the_reviewed_result_when_the_run_loses_the_link(self):
        self.invoke("--save", 0, "saved")
        data = json.loads(self.file.read_bytes())
        self.assertNotIn("private detail", self.file.read_text())
        self.assertEqual((data["attempt"], data["job"], data["tree"]), (2, 95, TREE))
        self.invoke("--check", 1, "merged")
        self.merge()
        self.invoke("--check", 0, "tree matches", reviewed=False)
        self.invoke("--check", 0, "2 s before merge")

    def test_never_create_a_link_after_merge_or_without_review(self):
        self.invoke("--save", 1, "review", reviewed=False)
        self.run["pull_requests"] = []
        self.invoke("--save", 1, "link")
        self.merge()
        self.run["pull_requests"] = [PR]
        self.invoke("--save", 1, "open")
        self.assertFalse(self.file.exists())

    def test_do_not_replace_a_record_or_accept_a_damaged_one(self):
        self.file.write_text("partial")
        self.invoke("--save", 1, "exists")
        self.assertEqual(self.file.read_text(), "partial")
        self.merge()
        self.invoke("--check", 1, "record")

    def test_refuse_a_different_preview_or_squash_parent(self):
        self.api["git/commits/" + PREVIEW] = commit(PREVIEW, HEAD, BASE)
        self.invoke("--save", 1, "parents")
        self.assertFalse(self.file.exists())
        self.api["git/commits/" + PREVIEW] = commit(PREVIEW, BASE, HEAD)
        self.invoke("--save", 0, "saved")
        self.merge()
        self.api["git/commits/" + MERGE] = commit(MERGE, HEAD)
        self.invoke("--check", 1, "parents")
        self.api["git/commits/" + MERGE] = dict(commit(MERGE, BASE), tree={"sha": HEAD})
        self.invoke("--check", 1, "tree")

    def test_no_late_or_contradictory_evidence(self):
        self.invoke("--save", 0, "saved")
        self.merge()
        self.pr["merged_at"] = JOB["completed_at"]
        self.invoke("--check", 1, "same second")
        self.merge()
        self.run["pull_requests"] = [dict(self.pr, number=8)]
        self.invoke("--check", 1, "link")

    def test_changed_job_branch_or_attempt_invalidates_the_record(self):
        self.invoke("--save", 0, "saved")
        self.merge()
        self.job["id"] = 96
        self.invoke("--check", 1, "record")
        self.job["id"] = 95
        self.pr["base"]["ref"] = "release"
        self.invoke("--check", 1, "record")
        self.pr["base"]["ref"] = "main"
        for row in (self.run, self.job, self.history["workflow_runs"][0]):
            row["run_attempt"] = 3
        self.invoke("--check", 1, "record")

    def test_push_during_collection_leaves_no_record(self):
        class MovingPR(dict):
            def __getitem__(self, path):
                if path == HISTORY:
                    self["pulls/7"] = dict(self["pulls/7"], head=dict(PR["head"], sha=TREE))
                return super().__getitem__(path)

        self.api = MovingPR(self.api)
        self.invoke("--save", 1, "review")
        self.assertFalse(self.file.exists())

    def test_a_later_attempt_on_an_older_run_can_supersede_the_selection(self):
        other = dict(self.run, id=41, run_number=11, run_started_at="2026-01-01T10:00:30Z")
        self.history.update(total_count=2, workflow_runs=[self.run, other])
        self.invoke("--save", 1, "competing")
        other.update(run_started_at="2026-01-01T09:30:00Z")
        self.invoke("--save", 0, "saved")

    def test_same_commit_on_different_branches_or_repositories(self):
        for side in ("head", "base"):
            link = self.run["pull_requests"][0][side]
            with self.subTest(side=side, field="ref"):
                link["ref"] = "release"
                self.invoke("--save", 1, "link")
                link["ref"] = self.pr[side]["ref"]
            with self.subTest(side=side, field="repo"):
                link["repo"] = {"id": 102}
                self.invoke("--save", 1, "link")
                link["repo"] = self.pr[side]["repo"]
        self.assertFalse(self.file.exists())

    def test_a_saved_link_needs_complete_identifiers(self):
        link = self.run["pull_requests"][0]
        link["number"] = 7.0
        self.invoke("--save", 1, "link")
        link["number"] = 7
        link["base"]["repo"]["id"] = 101.0
        self.invoke("--save", 1, "link")
        self.assertFalse(self.file.exists())

    def test_missing_links_do_not_hide_an_invalid_live_pr_number(self):
        self.invoke("--save", 0, "saved")
        self.merge()
        self.history["workflow_runs"][0]["pull_requests"] = []
        self.pr["number"] = 7.0
        self.invoke("--check", 1, "pr-link-number")

    def test_second_link_after_a_correct_link_prevents_save(self):
        self.run["pull_requests"].append(dict(self.pr, number=8))
        self.invoke("--save", 1, "link")
        self.assertFalse(self.file.exists())

    def test_second_link_in_history_prevents_confirmation(self):
        self.invoke("--save", 0, "saved")
        self.merge()
        self.history["workflow_runs"][0]["pull_requests"].append(dict(self.pr, number=8))
        self.invoke("--check", 1, "link")

    def test_history_row_must_identify_the_same_run_as_its_link(self):
        listed = self.history["workflow_runs"][0]
        for field, value in (("head_branch", "other"), ("path", "other.yml"),
                             ("repository", {"full_name": "org/other"}),
                             ("head_repository", {"full_name": "fork/project"})):
            with self.subTest(field=field):
                listed[field] = value
                self.invoke("--save", 1, "Different run")
                listed[field] = self.run[field]
        self.assertFalse(self.file.exists())

    def test_run_list_must_not_contradict_the_saved_link(self):
        self.invoke("--save", 0, "saved")
        self.merge()
        listed = self.history["workflow_runs"][0]
        listed["pull_requests"] = [dict(self.pr, number=8)]
        self.invoke("--check", 1, "link")
        listed["pull_requests"] = []
        self.invoke("--check", 0, "tree matches")

    def test_post_merge_check_rejects_a_competing_run_and_partial_history(self):
        self.invoke("--save", 0, "saved")
        self.merge()
        self.history["total_count"] = 2
        self.invoke("--check", 1, "incomplete")
        self.history["workflow_runs"].append(dict(self.run, id=43, run_number=13, status="queued"))
        self.invoke("--check", 1, "newer")

    def test_merge_check_honors_explicit_review_ids(self):
        self.invoke("--save", 0, "saved")
        self.merge()
        self.invoke("--check", 1, "review", head=TREE)

    def test_no_stale_success_during_a_new_attempt_or_run(self):
        self.history["workflow_runs"][0]["run_attempt"] = 3
        self.invoke("--save", 1, "attempt")
        self.history["workflow_runs"][0] = deepcopy(self.run)
        self.history["total_count"] = 2
        self.invoke("--save", 1, "incomplete")
        self.history["workflow_runs"].append(dict(self.run, id=43, run_number=13, status="queued"))
        self.invoke("--save", 1, "newer")
        self.assertFalse(self.file.exists())


if __name__ == "__main__":
    unittest.main()
