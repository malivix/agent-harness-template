"""Exercise the optional local record across a simulated squash merge."""

import json
import unittest
from contextlib import redirect_stdout
from copy import deepcopy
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
        output = StringIO()
        with redirect_stdout(output):
            value = probe_merge.main(args, self.api.__getitem__)
        self.assertEqual(value, code, output.getvalue())
        self.assertIn(message, output.getvalue())

    def merge(self):
        self.pr.update(state="closed", merge_commit_sha=MERGE, merged_at="2026-01-01T10:00:02Z")
        self.run["pull_requests"] = []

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
