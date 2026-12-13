"""Replay the three GitHub responses without a network or a token."""

import json
import subprocess
import sys
import unittest
from contextlib import redirect_stdout
from copy import deepcopy
from io import StringIO
from pathlib import Path
from tempfile import TemporaryDirectory

HEAD = "a" * 64
BASE = "b" * 64
REPO = {"id": 101, "full_name": "org/project"}
PR = {"number": 7, "state": "open", "draft": False, "merged_at": None,
      "head": {"sha": HEAD, "ref": "topic", "repo": REPO},
      "base": {"sha": BASE, "ref": "main", "repo": REPO}}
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

    def test_same_commits_do_not_identify_a_pull_request(self):
        for side in ("base", "head"):
            for field, value in (("ref", "release"), ("repo", {"id": 102})):
                with self.subTest(side=side, field=field):
                    link = deepcopy(PR)
                    link[side][field] = value
                    self.replay(1, "link", run={"pull_requests": [link]})

    def test_an_extra_link_conflicts_in_either_order(self):
        other = dict(PR, number=8)
        for links in ([PR, other], [other, PR]):
            with self.subTest(first=links[0]["number"]):
                self.replay(1, "link", run={"pull_requests": links})

    def test_a_fork_can_use_the_same_branch_name(self):
        fork = {"id": 102, "full_name": "fork/project"}
        pr = dict(PR, head=dict(PR["head"], repo=fork, ref="main"))
        run = dict(RUN, head_repository=fork, head_branch="main", pull_requests=[pr])
        self.replay(0, "required success", pr=pr, run=run)

    def test_two_incomplete_identities_cannot_confirm_a_match(self):
        cases = (("ref", ""), ("repo", dict(REPO, id=None)), ("repo", dict(REPO, id=True)))
        for field, value in cases:
            with self.subTest(field=field, value=value):
                pr = deepcopy(PR)
                pr["base"][field] = value
                self.replay(1, "link", pr=pr, run={"pull_requests": [pr]})

    def test_conflict_keeps_the_failed_job_and_merge_order(self):
        pr = {"state": "closed", "merged_at": "2026-01-01T09:59:59Z"}
        run = {"conclusion": "failure", "pull_requests": [dict(PR, number=8)]}
        report = self.replay(1, "link", pr=pr, run=run, job={"conclusion": "failure"})
        self.assertIn("required failure", report)
        self.assertIn("1 s after merge", report)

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


def fuzz_record(data):
    """Feed arbitrary bytes to the shared file and response decoder."""
    if __package__:
        from . import probe_merge
    else:
        import probe_merge

    def reject_constant(_):
        raise ValueError

    def reject_repeated(pairs):
        result = {}
        for key, value in pairs:
            if key in result:
                raise ValueError
            result[key] = value
        return result

    try:
        expected = json.loads(data, parse_constant=reject_constant, object_pairs_hook=reject_repeated)
    except (ValueError, RecursionError):
        expected = None
    try:
        actual = probe_merge.decode_record(data)
    except probe_merge.RecordError:
        if isinstance(expected, dict):
            raise AssertionError("rejected a valid record") from None
        return
    if not isinstance(expected, dict) or actual != expected:
        raise AssertionError("accepted an invalid or changed record")


class RecordCorpusTest(unittest.TestCase):
    def test_file_and_response_decoder(self):
        for seed in (b'{"job":95}\n', b'{"jobs":[{"id":95}]}', b'{"job":95,"jo\\u0062":96}',
                     b'{"run":NaN}', b'{"run":Infinity}', b'{"run":-Infinity}', b'\xff', b'[]'):
            with self.subTest(seed=seed):
                fuzz_record(seed)
                for index in range(len(seed)):
                    for value in (0, 34, 92, 255):
                        fuzz_record(seed[:index] + bytes([value]) + seed[index + 1:])


class ResponseTest(unittest.TestCase):
    def read(self, program):
        if __package__:
            from . import probe_merge
        else:
            import probe_merge
        return probe_merge.read_response([sys.executable, "-c", program])

    def test_cli_rejects_conflicting_fields_in_the_first_response(self):
        with TemporaryDirectory() as folder:
            gh = Path(folder) / "gh"
            gh.write_text("""#!/bin/sh
test "$1" = api && test "$2" = 'repos/{owner}/{repo}/actions/runs/42' || exit 1
test ! -e called || exit 1
: > called
printf '%s\\n' '{"id":42,"id":43}'
""")
            gh.chmod(0o700)
            tool = Path(__file__).with_name("probe_merge.py").resolve()
            result = subprocess.run(
                [sys.executable, "-B", tool, "7", "42", "--check-digest", "a" * 64],
                cwd=folder, env={"PATH": folder}, capture_output=True, text=True, timeout=5,
            )
        self.assertEqual(result.returncode, 1, result.stderr)
        self.assertIn("(record-duplicate)", result.stdout)
        self.assertEqual(result.stderr, "")

    def test_duplicate_repository_id_is_incomplete_evidence(self):
        with self.assertRaisesRegex(ValueError, "record-duplicate"):
            self.read("""print('{"repo":{"id":101,"id":102}}')""")

    def test_use_the_complete_github_response_or_reject_it(self):
        prefix = "import sys; sys.stdout.write('{}'.ljust(8 * 1024 * 1024"
        self.assertEqual(self.read(prefix + "))"), {})
        with self.assertRaisesRegex(ValueError, "record-response"):
            self.read(prefix + " + 1))")


if __name__ == "__main__":
    unittest.main()
