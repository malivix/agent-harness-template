"""Replay the three GitHub responses without a network or a token."""

from contextlib import redirect_stdout
from copy import deepcopy
from io import StringIO
import unittest

HEAD = "a" * 64
BASE = "b" * 64
REPO = {"full_name": "org/project"}
PR = {"number": 7, "state": "open", "draft": False, "merged_at": None,
      "head": {"sha": HEAD, "ref": "topic", "repo": REPO},
      "base": {"sha": BASE, "repo": REPO}}
RUN = {"id": 42, "run_attempt": 2, "path": ".github/workflows/ci.yml",
       "head_sha": HEAD, "head_branch": "topic", "head_repository": REPO,
       "repository": REPO, "event": "pull_request", "status": "completed",
       "conclusion": "success", "pull_requests": [PR]}
JOB = {"name": "required", "run_id": 42, "head_sha": HEAD, "run_attempt": 2,
       "status": "completed", "conclusion": "success", "completed_at": "2026-01-01T10:00:00Z"}


class MergeProbeTest(unittest.TestCase):
    def replay(self, code, message, *, pr=None, run=None, job=None, jobs=None, reviewed=True):
        if __package__:
            from . import probe_merge
        else:
            import probe_merge
        data = {"pulls/7": dict(PR, **(pr or {})), "actions/runs/42": dict(RUN, **(run or {})),
                "actions/runs/42/jobs?per_page=100": jobs or {
                    "total_count": 1, "jobs": [dict(JOB, **(job or {}))]}}
        args = ["7", "42"] + (["--reviewed", BASE, HEAD] if reviewed else [])
        output = StringIO()
        with redirect_stdout(output):
            result = probe_merge.main(args, data.__getitem__)
        self.assertEqual(result, code, output.getvalue())
        self.assertIn(message, output.getvalue())
        return output.getvalue()

    def test_open_needs_both_reviewed_commits_and_a_link(self):
        self.replay(0, "required success")
        self.replay(1, "review", reviewed=False)
        self.replay(1, "draft", pr={"draft": True})
        self.replay(1, "link", run={"pull_requests": []})
        for side in ("base", "head"):
            with self.subTest(side=side):
                self.replay(1, "review", pr={side: dict(PR[side], sha="c" * 64)})
                link = deepcopy(PR)
                link[side]["sha"] = "c" * 64
                self.replay(1, "link", run={"pull_requests": [link]})

    def test_never_substitute_a_different_run_or_job(self):
        for change in ({"event": "push"}, {"path": "other.yml"}, {"id": 43},
                       {"head_sha": BASE}, {"head_branch": "other"},
                       {"head_repository": {"full_name": "fork/project"}}):
            with self.subTest(change=change):
                self.replay(1, "run", run=change)
        for change in ({"run_id": 43}, {"head_sha": BASE}, {"run_attempt": 1},
                       {"name": "full"}):
            with self.subTest(change=change):
                self.replay(1, "job", job=change)
        for rows in ([JOB], [JOB, JOB]):
            self.replay(1, "job", jobs={"total_count": 2, "jobs": rows})

    def test_no_attempt_or_incomplete_pr_record(self):
        for attempt in (None, 0, True, "2"):
            with self.subTest(attempt=attempt):
                self.replay(1, "attempt", run={"run_attempt": attempt}, job={"run_attempt": attempt})
        self.replay(1, "record", pr={"head": {}})

    def test_only_completed_success_counts(self):
        for change in ({"status": "in_progress", "conclusion": None},
                       {"conclusion": "cancelled"}, {"conclusion": "skipped"},
                       {"conclusion": "failure"}):
            with self.subTest(change=change):
                self.replay(1, "run", run=change)
                self.replay(1, "required", job=change)
        self.replay(1, "time", job={"completed_at": None})

    def test_order_and_eventual_outcome_are_separate(self):
        for second, code, result in (("01", 0, "before"), ("00", 1, "same second")):
            pr = {"state": "closed", "merged_at": f"2026-01-01T10:00:{second}Z"}
            self.replay(code, result, pr=pr, reviewed=False)
        pr = {"state": "closed", "merged_at": "2026-01-01T09:59:59Z"}
        for final in ("success", "failure"):
            report = self.replay(1, "after", pr=pr, reviewed=False, job={"conclusion": final},
                                 run={"conclusion": final, "pull_requests": []})
            self.assertIn("required " + final, report)
            self.assertIn("link", report)
        self.replay(1, "time", pr=dict(pr, merged_at="invalid"))
        self.replay(1, "closed", pr=dict(pr, merged_at=None))

    def test_linked_success_one_second_late_is_too_late(self):
        pr = {"state": "closed", "merged_at": "2026-01-01T09:59:59Z"}
        self.replay(1, "1 s after merge", pr=pr, reviewed=False)

    def test_report_the_reason_for_a_timeout(self):
        self.replay(1, "required timed_out", job={"conclusion": "timed_out"})

    def test_missing_link_does_not_confirm_a_historical_pass(self):
        pr = {"state": "closed", "merged_at": "2026-01-01T10:01:00Z"}
        report = self.replay(1, "link", pr=pr, run={"pull_requests": []})
        self.assertIn("before", report)


if __name__ == "__main__":
    unittest.main()
