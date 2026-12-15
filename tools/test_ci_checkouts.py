"""Replay the two CI jobs through the optional squash comparison."""

import json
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
    from .test_merge_record import HISTORY, MERGE, PREVIEW, TREE, commit
    from .test_probe_merge import BASE, HEAD, JOB, PR, RUN
else:
    import probe_merge
    from test_merge_record import HISTORY, MERGE, PREVIEW, TREE, commit
    from test_probe_merge import BASE, HEAD, JOB, PR, RUN

HELP_SECONDS = 5
CHECKOUT = "Run actions/checkout@" + "3" * 40
STAMP = "2026-01-01T09:59:30.1234567Z "
COMMAND = "[command]/usr/bin/git log -1 --format=%H"
COUNT = "1 passed, 0 failed, 0 unknown, 0 deferred, 0 skipped. Logs: "


INSTALLED = "installed runner: core steps run from the default-branch gates file in the branch pass"
BRANCH_TOTAL = COUNT.replace("0 skipped", "3 skipped") + "/private/branch"
INSTALLED_TOTAL = "8 passed, 0 failed, 0 unknown, 0 deferred, 2 skipped. Logs: /private/installed"


def step(name):
    return {"name": name, "status": "completed", "conclusion": "success"}


def log(tier):
    lines = [
        "##[group]" + CHECKOUT, COMMAND, PREVIEW, "##[group]Run cargo install",
        f"##[group]Run harness verify {tier} --ci", "##[endgroup]",
        "merge-base run: " + BASE, COUNT + "/private/base",
        "branch run: the branch's own steps gate; core steps report",
        BRANCH_TOTAL, "Post job cleanup.",
    ]
    return "".join(STAMP + line + "\n" for line in lines)


def path_report(count, *, branch=False):
    lines = [f"PASS      protected-diff: 44 examined in 0.0 s, {count} findings on rows that do not gate"]
    lines.extend(f"file{i}: protected-diff: a core path changed; review it" for i in range(min(count, 10)))
    if count > 10:
        lines.append("log: /private/base/protected-diff.log")
    before = COUNT.replace("0 skipped", "3 skipped") if branch else COUNT
    return log("full").replace(before, "".join(line + "\n" + STAMP for line in lines) + before)


class Checkouts(unittest.TestCase):
    def setUp(self):
        folder = TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.file = Path(folder.name) / "link.json"
        self.pr = deepcopy(dict(PR, merge_commit_sha=PREVIEW))
        self.run = deepcopy(dict(RUN, run_number=12, run_started_at="2026-01-01T09:50:00Z",
                                 pull_requests=[self.pr]))
        self.jobs = [dict(JOB, id=95)]
        self.api = {"pulls/7": self.pr, "actions/runs/42": self.run,
                    HISTORY: {"total_count": 1, "workflow_runs": [deepcopy(self.run)]},
                    "actions/runs/42/jobs?per_page=100": {"total_count": 3, "jobs": self.jobs},
                    "git/commits/" + PREVIEW: commit(PREVIEW, BASE, HEAD),
                    "git/commits/" + MERGE: commit(MERGE, BASE)}
        for number, name in enumerate(("fast", "full"), 96):
            steps = [step(CHECKOUT), step(f"Run harness verify {name} --ci")]
            self.jobs.append(dict(JOB, name=name, id=number, steps=steps))
            self.api[f"actions/jobs/{number}/logs"] = log(name)

    def compare_output(self, args, code, message):
        output = StringIO()
        with redirect_stdout(output):
            value = probe_merge.main(args, self.api.__getitem__)
        report = output.getvalue()
        self.assertEqual(value, code, report)
        self.assertIn(message, report)
        self.assertNotIn("/private", report)
        return report

    def invoke(self, mode, code, message, digest=None):
        argument = str(self.file) if digest is None else digest
        args = ["7", "42", "--reviewed", BASE, HEAD, mode, argument, "--checkouts"]
        report = self.compare_output(args, code, message)
        if mode == "--save" and code:
            self.assertFalse(self.file.exists())
        return report

    def audit(self, code, message):
        report = self.compare_output(["7", "42", "--audit-merged"], code, message)
        self.assertNotIn("Saved PR link", report)
        self.assertNotIn("Record SHA-256", report)
        if code:
            self.assertIn("help:", report)
        return report

    def use_installed_jobs(self):
        for number, tier in enumerate(("fast", "full"), 96):
            original = log(tier) if tier == "fast" else path_report(1)
            prefix, rest = original.split(STAMP + "merge-base run: " + BASE + "\n")
            metadata = [
                f"\x1b[36;1mharness verify {tier} --ci\x1b[0m",
                "shell: /usr/bin/bash -e {0}", "env:", "  TRIAL: /private",
            ]
            prefix = prefix.replace("##[endgroup]", ("\n" + STAMP).join([*metadata, "##[endgroup]"]))
            paths = rest.split(STAMP + COUNT)[0]
            self.api[f"actions/jobs/{number}/logs"] = (
                prefix + STAMP + INSTALLED + "\n" + paths
                + STAMP + "Slowest steps (ms) test=5\n"
                + STAMP + INSTALLED_TOTAL + "\n" + STAMP + "Post job cleanup.\n"
            )

    def test_select_same_record_before_and_after_a_squash(self):
        # SHA-256 of the explicit run 42 record at 97dc96a.
        digest = "37307c7133c48a587a23887d9d1c0d5efb7d4a274b6770bf26bb728f52cf299f"
        self.invoke("--save", 0, "tree saved")
        self.assertEqual(sha256(self.file.read_bytes()).hexdigest(), digest)
        self.file.unlink()
        older = dict(self.run, id=44, run_number=11, run_started_at="2026-01-01T09:30:00Z")
        push = dict(self.run, event="push", id=43, run_number=13)
        history = self.api[HISTORY]
        history.update(total_count=3, workflow_runs=[older, self.run, push])
        args = ["7", "--checkouts"]
        self.compare_output(args + ["--reviewed", BASE, HEAD, "--save", str(self.file)], 0, "run 42 attempt 2")
        self.assertEqual(sha256(self.file.read_bytes()).hexdigest(), digest)
        self.merge_pr()
        self.run["pull_requests"] = []
        history["workflow_runs"].reverse()
        self.compare_output(args + ["--check", str(self.file)], 0, "tree matches")
        self.file.unlink()
        self.compare_output(args + ["--check-digest", digest], 0, "tree matches")
        self.compare_output(["7", "--audit-merged"], 1, "record-run-link")

    def test_select_installed_review_run_and_keep_both_log_checks(self):
        self.use_installed_jobs()
        self.run["event"] = "pull_request_review"
        self.api[HISTORY]["workflow_runs"] = [deepcopy(self.run)]
        args = ["7", "--installed", "--reviewed", BASE, HEAD, "--save", str(self.file)]
        self.compare_output(args, 0, "full protected-diff findings=1")
        self.assertEqual(json.loads(self.file.read_bytes())["event"], "pull_request_review")
        self.file.unlink()
        for tier in (96, 97):
            path = f"actions/jobs/{tier}/logs"
            original = self.api[path]
            self.api[path] = original.replace(PREVIEW, HEAD)
            self.compare_output(args, 1, "checkout-mismatch")
            self.assertFalse(self.file.exists())
            self.api[path] = original

    def test_selection_rejects_stale_ambiguous_and_incomplete_history(self):
        args = ["7", "--checkouts", "--reviewed", BASE, HEAD, "--save", str(self.file)]
        later = dict(self.run, id=43, run_number=13)
        retry = dict(self.run, id=41, run_number=11, run_started_at="2026-01-01T10:00:30Z")
        for rows, total, problem in (
            ([], 0, "no PR run"), ([self.run], 2, "incomplete"),
            ([self.run, dict(later, conclusion="failure")], 2, "unsuccessful"),
            ([dict(later, conclusion="failure"), self.run], 2, "unsuccessful"),
            ([dict(later, status="queued"), self.run], 2, "unsuccessful"),
            ([self.run, retry], 2, "competing"),
            ([self.run, dict(later, run_number=12)], 2, "ambiguous"),
            ([self.run, dict(later, id=42)], 2, "ambiguous"),
            ([self.run, dict(later, event="push", id=42)], 2, "ambiguous"),
            ([dict(self.run, run_number=True)], 1, "invalid"),
            ([self.run, dict(later, event=None)], 2, "invalid"),
            ([self.run, dict(later, event="pull_request ", conclusion="failure")], 2, "invalid"),
            ([dict(self.run, id=42.0)], 1, "invalid"),
            ([dict(self.run, pull_requests=[])], 1, "link"),
            ([dict(self.run, run_attempt=1)], 1, "attempt"),
            ([dict(self.run, head_branch="other")], 1, "Different run"),
        ):
            with self.subTest(problem=problem):
                self.file.unlink(missing_ok=True)
                self.api[HISTORY].update(workflow_runs=rows, total_count=total)
                self.compare_output(args, 1, problem)
                self.assertFalse(self.file.exists())

    def test_selection_needs_integer_run_numbers_in_the_direct_response(self):
        self.merge_pr()
        for listed, direct in ((1, True), (12, 12.0)):
            self.api[HISTORY]["workflow_runs"][0]["run_number"] = listed
            self.run["run_number"] = direct
            with self.subTest(direct=direct):
                self.compare_output(["7", "--audit-merged"], 1, "attempt changed")

    def test_selection_rechecks_history_after_reading_logs(self):
        class NewRun(dict):
            def __getitem__(self, path):
                if path == "actions/jobs/97/logs":
                    history = self[HISTORY]
                    history["total_count"] += 1
                    history["workflow_runs"].append(self.extra)
                return super().__getitem__(path)

        self.api = NewRun(self.api)
        args = ["7", "--installed", "--reviewed", BASE, HEAD, "--save", str(self.file)]
        self.use_installed_jobs()
        for extra, reason in (
            (dict(RUN, id=43, run_number=13, status="queued"), "competing"),
            (dict(self.run, id=43, run_number=True, run_started_at="2026-01-01T09:30:00Z"), "invalid"),
        ):
            self.api.extra = extra
            self.api[HISTORY] = {"total_count": 1, "workflow_runs": [deepcopy(self.run)]}
            self.compare_output(args, 1, reason)
            self.assertFalse(self.file.exists())

    def test_selection_needs_checkout_mode_and_review_before_history(self):
        self.api = {"pulls/7": self.pr}
        args = ["7", "--save", str(self.file)]
        self.compare_output(args, 1, "run ID")
        self.compare_output(args + ["--checkouts", "--reviewed", BASE, TREE], 1, "review")
        self.assertFalse(self.file.exists())

    def test_selected_job_cannot_supply_notices_missing_from_a_saved_record(self):
        self.api["actions/jobs/97/logs"] = path_report(2)
        self.invoke("--save", 0, "tree saved")
        record = json.loads(self.file.read_bytes())
        del record["full_protected_sha256"]
        self.file.write_text(json.dumps(record))
        self.merge_pr()
        args = ["7", "--checkouts", "--check", str(self.file)]
        report = self.compare_output(args, 1, "record-notices")
        self.assertIn("help:", report)
        self.assertNotIn("tree matches", report)

    def test_step_results_bind_the_record_even_when_the_totals_match(self):
        results = "Step results v1 REPORT-FAIL=core SKIP=fmt SKIP=test@#3 SKIP=#4"
        key = "actions/jobs/96/logs"
        original = log("fast")
        self.api[key] = original.replace(BRANCH_TOTAL, results + "\n" + STAMP + BRANCH_TOTAL)
        output = self.invoke("--save", 0, "fast rows REPORT-FAIL=1 SKIP=3")
        self.assertIn("full rows unavailable", output)
        self.assertNotIn("=core", output)
        self.assertNotIn("=core", self.file.read_text())
        digest = sha256(self.file.read_bytes()).hexdigest()
        self.pr.update(state="closed", merge_commit_sha=MERGE, merged_at="2026-01-01T10:00:02Z")
        self.run["pull_requests"] = []
        saved = self.api[key]
        for mode, value in (("--check", None), ("--check-digest", digest)):
            self.api[key] = saved
            self.invoke(mode, 0, "tree matches", value)
            for changed in (original, saved.replace("REPORT-FAIL", "PASS"),
                            saved.replace("REPORT-FAIL", "REPORT-PASS"), saved.replace("=fmt", "=lint")):
                self.api[key] = changed
                self.invoke(mode, 1, "differs", value)

    def test_counted_reports_bind_findings_even_when_the_totals_match(self):
        key = "actions/jobs/96/logs"
        rows = "Step results v2 REPORT:4=check SKIP=fmt SKIP=test@#3 SKIP=#4"
        saved = log("fast").replace(BRANCH_TOTAL, rows + "\n" + STAMP + BRANCH_TOTAL)
        self.api[key] = saved
        report = self.invoke("--save", 0, "fast rows REPORT=1 SKIP=3 report-findings=4")
        self.assertNotIn("=check", report)
        self.assertNotIn("=check", self.file.read_text())
        digest = sha256(self.file.read_bytes()).hexdigest()
        self.pr.update(state="closed", merge_commit_sha=MERGE, merged_at="2026-01-01T10:00:02Z")
        self.run["pull_requests"] = []
        for mode, value in (("--check", None), ("--check-digest", digest)):
            self.api[key] = saved
            self.invoke(mode, 0, "tree matches", value)
            self.api[key] = saved.replace("REPORT:4", "REPORT:0")
            self.invoke(mode, 1, "differs", value)

    def test_counted_reports_require_complete_canonical_counts(self):
        key = "actions/jobs/96/logs"
        valid = "Step results v2 REPORT:0=build SKIP=test SKIP=fmt SKIP=doc"
        self.api[key] = log("fast").replace(BRANCH_TOTAL, valid + "\n" + STAMP + BRANCH_TOTAL)
        self.invoke("--save", 0, "report-findings=0")
        self.file.unlink()
        for field in ("REPORT", "PASS:0", "REPORT-FAIL:1", "REPORT:", "REPORT:-1", "REPORT:04",
                      "REPORT:1:0", "REPORT:４", "REPORT:18446744073709551616", "PASS"):
            line = f"Step results v2 {field}=build SKIP=test SKIP=fmt SKIP=doc"
            self.api[key] = log("fast").replace(BRANCH_TOTAL, line + "\n" + STAMP + BRANCH_TOTAL)
            self.invoke("--save", 1, "checkout-rows")

    def test_installed_report_counts_keep_unit_order_in_the_digest(self):
        self.use_installed_jobs()
        key = "actions/jobs/96/logs"
        rows = ("Step results v2 REPORT:0=test@#1 REPORT:4=test@#2 REPORT:9=scan "
                "REPORT-FAIL=core PASS=c PASS=d PASS=e PASS=f SKIP=g SKIP=h")
        saved = self.api[key].replace(INSTALLED_TOTAL, rows + "\n" + STAMP + INSTALLED_TOTAL)
        self.api[key] = saved
        args = ["7", "42", "--reviewed", BASE, HEAD, "--installed"]
        report = self.compare_output(args + ["--save", str(self.file)], 0, "report-findings=13")
        self.assertIn("REPORT-FAIL=1", report)
        self.assertNotIn("test@", report)
        self.pr.update(state="closed", merge_commit_sha=MERGE, merged_at="2026-01-01T10:00:02Z")
        self.run["pull_requests"] = []
        self.compare_output(args + ["--check", str(self.file)], 0, "tree matches")
        self.api[key] = saved.replace("0=test@#1 REPORT:4", "4=test@#1 REPORT:0")
        self.compare_output(args + ["--check", str(self.file)], 1, "differs")

    def test_installed_step_results_follow_timing_and_match_totals(self):
        self.use_installed_jobs()
        rows = "Step results v1 PASS=one REPORT=two PASS=a PASS=b PASS=c PASS=d PASS=e PASS=f SKIP=g SKIP=h"
        for number in (96, 97):
            key = f"actions/jobs/{number}/logs"
            self.api[key] = self.api[key].replace(INSTALLED_TOTAL, rows + "\n" + STAMP + INSTALLED_TOTAL)
        args = ["7", "42", "--reviewed", BASE, HEAD, "--save", str(self.file), "--installed"]
        report = self.compare_output(args, 0, "fast rows PASS=7 REPORT=1 SKIP=2")
        self.assertIn("full rows PASS=7 REPORT=1 SKIP=2", report)
        self.assertEqual(report.count("report-findings=unavailable"), 2)
        self.assertNotIn("=one", report)
        self.file.unlink()
        full = "actions/jobs/97/logs"
        self.api[full] = self.api[full].replace("PASS=b", "SKIP=b")
        self.compare_output(args, 1, "checkout-rows")
        self.assertFalse(self.file.exists())

    def test_reject_incomplete_or_misplaced_step_results(self):
        key = "actions/jobs/96/logs"
        valid = "Step results v1 PASS=build SKIP=test SKIP=fmt SKIP=doc"
        for bad in ("", " REPORT=build", " FAIL=build", " PASS=build SKIP=fmt",
                    " PASS=build SKIP=test SKIP=fmt SKIP=build", " PASS=" + "a" * 33 + " SKIP=x SKIP=y SKIP=z",
                    " PASS=build SKIP=test SKIP=fmt SKIP=doc@#1",
                    " PASS=build SKIP=test SKIP=fmt SKIP=/private",
                    " PASS=build SKIP=test SKIP=fmt SKIP=doc "):
            line = "Step results v1" + bad
            self.api[key] = log("fast").replace(BRANCH_TOTAL, line + "\n" + STAMP + BRANCH_TOTAL)
            self.invoke("--save", 1, "checkout-rows")
        for marker in ("merge-base run:", "1 passed", "Post job cleanup."):
            self.api[key] = log("fast").replace(marker, valid + "\n" + STAMP + marker)
            self.invoke("--save", 1, "checkout-rows")

    def test_step_display_never_accepts_an_overlong_line(self):
        rows = "Step results v1 PASS=test" + "".join(f" SKIP=x{index}" for index in range(500))
        total = BRANCH_TOTAL.replace("3 skipped", "500 skipped")
        self.api["actions/jobs/96/logs"] = log("fast").replace(BRANCH_TOTAL, rows + "\n" + STAMP + total)
        self.invoke("--save", 1, "checkout-rows")

    def test_installed_jobs_bind_the_record_and_show_only_one_summary(self):
        self.use_installed_jobs()
        save = ["7", "42", "--reviewed", BASE, HEAD, "--save", str(self.file)]
        self.compare_output(save + ["--checkouts"], 1, "fast")
        self.assertFalse(self.file.exists())
        report = self.compare_output(save + ["--installed"], 0, "fast installed printed 8 passed")
        self.assertIn("full installed printed 8 passed", report)
        self.assertIn("2 skipped", report)
        self.assertNotIn("base printed", report)
        self.assertNotIn("file0", report)
        self.assertNotIn("test=5", report)
        self.assertEqual(json.loads(self.file.read_bytes())["runner"], "installed")
        digest = sha256(self.file.read_bytes()).hexdigest()
        self.pr.update(state="closed", merged_at="2026-01-01T10:00:01Z", merge_commit_sha=MERGE)
        self.run["pull_requests"] = []
        for option, value in (("--check", str(self.file)), ("--check-digest", digest)):
            args = ["7", "42", option, value]
            self.compare_output(args, 1, "differs")
            self.compare_output(args + ["--installed"], 0, "squash tree matches")

    def test_installed_audit_keeps_time_link_and_tree_checks(self):
        self.use_installed_jobs()
        args = ["7", "42", "--audit-merged", "--installed"]
        self.pr.update(state="closed", merged_at="2026-01-01T10:00:01Z", merge_commit_sha=MERGE)
        self.compare_output(args, 0, "No pre-merge record checked")
        self.run["pull_requests"] = []
        self.compare_output(args, 1, "record-run-link")
        self.pr["merged_at"] = "2026-01-01T09:59:59Z"
        self.compare_output(args, 1, "record-time")
        self.api["git/commits/" + MERGE]["tree"]["sha"] = HEAD
        self.compare_output(args, 1, "checkout-tree")

    def test_installed_mode_rejects_mixed_incomplete_or_conflicting_reports(self):
        args = ["7", "42", "--reviewed", BASE, HEAD, "--installed", "--save", str(self.file)]
        self.compare_output(args, 1, "fast")
        self.use_installed_jobs()
        fast, full = "actions/jobs/96/logs", "actions/jobs/97/logs"
        clean = self.api[full]
        self.api[full] = log("full")
        self.compare_output(args, 1, "full")
        for old, new in (
            (INSTALLED, ""), (INSTALLED, INSTALLED + "\n" + STAMP + INSTALLED),
            (INSTALLED, "merge-base run: " + BASE + "\n" + STAMP + INSTALLED),
            ("##[endgroup]", "missing"), ("1 findings", "2 findings"),
            ("test=5", "test=5 test=5"), ("0 unknown", "1 unknown"),
            ("0 failed", "1 failed"), ("0 deferred", "1 deferred"),
            ("8 passed", "0 passed"), (INSTALLED_TOTAL, ""),
            (INSTALLED_TOTAL, INSTALLED_TOTAL + "\n" + STAMP + INSTALLED_TOTAL),
            ("Post job cleanup.", "##[group]Run other\n" + STAMP + "Post job cleanup."),
        ):
            with self.subTest(old=old, new=new):
                self.assertIn(old, clean)
                self.api[full] = clean.replace(old, new)
                self.compare_output(args, 1, "full")
                self.assertFalse(self.file.exists())
        self.api[full] = clean
        self.api[fast] = self.api[fast].replace(PREVIEW, HEAD)
        self.compare_output(args, 1, "checkout-mismatch")

    def test_installed_jobs_refuse_extra_results_in_paths_or_headers(self):
        self.use_installed_jobs()
        args = ["7", "42", "--installed", "--reviewed", BASE, HEAD, "--save", str(self.file)]
        full = "actions/jobs/97/logs"
        clean = self.api[full]
        for old, new in (
            ("review it", "review it " + INSTALLED_TOTAL),
            ("##[endgroup]", "Slowest steps (ms) other=8\n" + STAMP + "##[endgroup]"),
            ("##[endgroup]", "installed runner: extra\n" + STAMP + "##[endgroup]"),
            (INSTALLED_TOTAL, INSTALLED_TOTAL + " " + INSTALLED_TOTAL),
        ):
            with self.subTest(old=old, new=new):
                self.file.unlink(missing_ok=True)
                self.assertIn(old, clean)
                self.api[full] = clean.replace(old, new)
                self.compare_output(args, 1, "full")
                self.assertFalse(self.file.exists())

    def test_isolated_script_can_run_outside_the_template(self):
        result = subprocess.run(
            [sys.executable, "-I", "-B", probe_merge.__file__, "--help"],
            cwd=self.file.parent, capture_output=True, text=True, check=False, timeout=HELP_SECONDS,
        )
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("--installed", result.stdout)

    def test_installed_mode_needs_a_record_or_audit(self):
        self.compare_output(["7", "42", "--installed", "--reviewed", BASE, HEAD], 1, "checkout-mode")

    def test_audit_reports_matching_trees_without_excusing_a_late_or_unlinked_run(self):
        self.pr.update(state="closed", merge_commit_sha=MERGE)
        for time, is_linked, code, message in (
            ("09:59:48", False, 1, "12 s after merge"),
            ("09:59:48", True, 1, "12 s after merge"),
            ("10:00:00", True, 1, "same second as merge"),
            ("10:00:01", False, 1, "no matching PR link"),
            ("10:00:01", True, 0, "1 s before merge"),
        ):
            with self.subTest(time=time, is_linked=is_linked):
                self.pr["merged_at"] = f"2026-01-01T{time}Z"
                self.run["pull_requests"] = [self.pr] if is_linked else []
                report = self.audit(code, message)
                self.assertIn("The checkout tree matches the squash", report)
                self.assertIn("No pre-merge record checked", report)
                if code:
                    self.assertIn("record-run-link" if time == "10:00:01" else "record-time", report)

    def test_audit_rejects_open_pr_wrong_tree_and_superseded_attempt(self):
        self.assertIn("record-open", self.audit(1, "must be merged"))
        self.pr.update(state="closed", merged_at="2026-01-01T10:00:01Z", merge_commit_sha=MERGE)
        self.api["git/commits/" + MERGE]["tree"]["sha"] = HEAD
        self.audit(1, "differs from the squash")
        self.api["git/commits/" + MERGE]["tree"]["sha"] = TREE
        self.api[HISTORY]["workflow_runs"][0]["run_attempt"] += 1
        self.audit(1, "attempt changed")

    def test_audit_needs_a_job_id_and_both_live_links_to_pass(self):
        self.pr.update(state="closed", merged_at="2026-01-01T10:00:01Z", merge_commit_sha=MERGE)
        self.jobs[0]["id"] = True
        self.assertIn("record-job", self.audit(1, "invalid job ID"))
        self.jobs[0]["id"] = 95
        self.api[HISTORY]["workflow_runs"][0]["pull_requests"] = []
        report = self.audit(1, "no matching PR link in the run history")
        self.assertIn("record-history-link", report)

    def test_audit_explains_a_failed_job_before_reading_checkouts(self):
        self.pr.update(state="closed", merged_at="2026-01-01T10:00:01Z", merge_commit_sha=MERGE)
        self.jobs[0]["conclusion"] = "failure"
        report = self.audit(1, "required failure")
        self.assertIn("record-result", report)
        self.assertNotIn("CI checkout", report)

    def test_one_job_checked_out_the_branch_instead_of_the_preview(self):
        key = "actions/jobs/97/logs"
        self.api[key] = log("full").replace(PREVIEW, HEAD)
        self.invoke("--save", 1, "checkout")
        self.api[key] = log("full")
        self.invoke("--save", 0, PREVIEW)
        self.assertEqual(json.loads(self.file.read_bytes())["tree"], TREE)

    def test_require_the_same_successful_attempt_for_both_jobs_and_steps(self):
        for change in ({"run_attempt": 1}, {"head_sha": BASE}, {"run_id": 41},
                       {"id": 95}, {"status": "in_progress"}, {"conclusion": "skipped"},
                       {"completed_at": "2026-01-01T10:00:01Z"}, {"steps": []}):
            with self.subTest(change=change):
                original = self.jobs[1]
                self.jobs[1] = dict(original, **change)
                self.invoke("--save", 1, "fast")
                self.jobs[1] = original

    def test_skipped_and_duplicate_verify_steps_do_not_count(self):
        steps = self.jobs[2]["steps"]
        steps[1]["conclusion"] = "skipped"
        self.invoke("--save", 1, "full")
        steps[1]["conclusion"] = "success"
        steps.append(steps[1])
        self.invoke("--save", 1, "full")

    def test_require_the_checkout_command_inside_the_corresponding_step(self):
        for old, new in ((CHECKOUT, "Run unrelated"), (COMMAND, "unrelated"),
                         (COMMAND, COMMAND + "\n" + STAMP + COMMAND),
                         (COMMAND, "##[group]Run something\n" + STAMP + COMMAND),
                         ("Run harness verify full", "Run harness verify fast"),
                         (STAMP + PREVIEW, PREVIEW)):
            with self.subTest(change=new):
                self.api["actions/jobs/97/logs"] = log("full").replace(old, new)
                self.invoke("--save", 1, "full")

    def test_one_summary_for_each_scope_in_the_verify_step(self):
        branch = "branch run: the branch's own steps gate; core steps report"
        for old, new in ((BASE, HEAD), (branch, "missing"), (COUNT, "absent"),
                         ("0 failed", "1 failed"), ("0 unknown", "1 unknown"),
                         (branch, COUNT + "/other\n" + STAMP + branch),
                         (branch, "##[group]Run unrelated\n" + STAMP + branch),
                         (branch, "Post job cleanup.\n" + STAMP + branch),
                         ("Post job cleanup.", ""), ("/private/branch", "/private/base")):
            with self.subTest(change=new):
                self.api["actions/jobs/96/logs"] = log("fast").replace(old, new)
                self.invoke("--save", 1, "fast")
        self.api["actions/jobs/96/logs"] = log("fast")
        output = self.invoke("--save", 0, "fast base printed 1 passed")
        self.assertIn("full branch printed 1 passed, 0 failed, 0 unknown, 0 deferred, 3 skipped", output)
        self.assertIn("REPORT", output)

    def test_full_base_prints_protected_paths_before_the_totals(self):
        for count in (1, 10, 11, 27):
            with self.subTest(count=count):
                self.api["actions/jobs/97/logs"] = path_report(count)
                self.invoke("--save", 0, "full base printed 1 passed")
                self.file.unlink()

    def merge_pr(self):
        self.pr.update(state="closed", merged_at="2026-01-01T10:00:01Z", merge_commit_sha=MERGE)

    def assert_private_notices(self, report):
        for text in (report, self.file.read_text()):
            self.assertNotIn("file0", text)
            self.assertNotIn("a core path changed", text)
            self.assertNotIn("review it", text)

    def test_protected_notices_bind_the_visible_rows_and_totals(self):
        key = "actions/jobs/97/logs"
        self.api[key] = original = path_report(27)
        report = self.invoke("--save", 0, "tree saved")
        digest = sha256(self.file.read_bytes()).hexdigest()
        self.merge_pr()
        self.run["pull_requests"] = []
        for mode, value in (("--check", None), ("--check-digest", digest)):
            self.api[key] = original.replace("0.0 s", "8.0 s").replace("/private/base", "/private/moved")
            self.invoke(mode, 0, "tree matches", value)
            for name, change in (
                ("removed", log("full")), ("count", path_report(28)), ("cap", path_report(10)),
                ("scope", original.replace("44 examined", "45 examined")),
                ("last path", original.replace("file9", "other")),
                ("reason", original.replace("a core path", "another path")),
                ("remedy", original.replace("review it", "inspect it")),
                ("order", original.replace("file0", "tmp").replace("file1", "file0").replace("tmp", "file1")),
            ):
                with self.subTest(mode=mode, change=name):
                    self.api[key] = change
                    self.invoke(mode, 1, "differs", value)
        self.assertIn("full protected-diff findings=27 shown=10", report)
        self.assert_private_notices(report)

    def test_installed_protected_notices_are_separate_from_plain_reports(self):
        self.use_installed_jobs()
        key = "actions/jobs/97/logs"
        rows = ("Step results v2 PASS=protected-diff REPORT:0=lint PASS=a PASS=b "
                "PASS=c PASS=d PASS=e PASS=f SKIP=g SKIP=h")
        self.api[key] = self.api[key].replace(INSTALLED_TOTAL, rows + "\n" + STAMP + INSTALLED_TOTAL)
        args = ["7", "42", "--installed"]
        report = self.compare_output(args + ["--reviewed", BASE, HEAD, "--save", str(self.file)],
                                     0, "report-findings=0")
        self.merge_pr()
        self.api[key] = self.api[key].replace("file0", "new-file")
        self.compare_output(args + ["--check", str(self.file)], 1, "differs")
        self.assertIn("full protected-diff findings=1 shown=1", report)
        self.assert_private_notices(report)
        self.compare_output(args + ["--audit-merged"], 0, "full protected-diff findings=1 shown=1")

    def test_absent_notices_leave_the_record_unchanged_and_do_not_imply_zero(self):
        report = self.invoke("--save", 0, "tree saved")
        self.assertNotIn("protected-diff", report)
        self.assertNotIn("full_protected_sha256", json.loads(self.file.read_bytes()))
        self.merge_pr()
        self.api["actions/jobs/97/logs"] = path_report(1)
        self.invoke("--check", 1, "differs")

    def test_path_report_cannot_hide_or_replace_a_result(self):
        header = "PASS      protected-diff:"
        for old, new in (
            (header, "FAIL      protected-diff:"),
            (header, "PASS      other:"),
            ("44 examined", "0 examined"),
            ("27 findings", "10 findings"),
            ("27 findings", "0 findings"),
            ("27 findings", "9" * 5000 + " findings"),
            ("file9: protected-diff:", "file9: another:"),
            ("file9:", "FAIL      another:"),
            ("file9:", "SKIP      another:"),
            ("file9:", "DEFER     another:"),
            ("file9:", "GATE-DIFF another:"),
            ("file9:", "##[group]Run other"),
            ("file9:", COUNT + "/private/other"),
            ("log: /private/base", "log: /private/other"),
            (COUNT + "/private/base", COUNT.replace("0 failed", "1 failed") + "/private/base"),
            (COUNT + "/private/base", COUNT.replace("1 passed", "0 passed") + "/private/base"),
        ):
            with self.subTest(change=old):
                self.api["actions/jobs/97/logs"] = path_report(27).replace(old, new)
                self.invoke("--save", 1, "full")
        self.api["actions/jobs/97/logs"] = path_report(1, branch=True)
        self.invoke("--save", 1, "full")
        self.api["actions/jobs/97/logs"] = log("full")
        self.api["actions/jobs/96/logs"] = path_report(1).replace("verify full", "verify fast")
        self.invoke("--save", 1, "fast")

    def test_incomplete_records_identify_the_job_and_do_not_leak_content(self):
        for change in (None, "/private/omitted", "", 0):
            with self.subTest(change=change):
                self.api["actions/jobs/97/logs"] = change
                self.invoke("--save", 1, "full")
        self.api["actions/jobs/97/logs"] = log("full")
        self.jobs[2]["steps"][0]["name"] = None
        self.invoke("--save", 1, "full")

    def test_digest_keeps_both_checkout_checks_after_the_record_is_removed(self):
        self.invoke("--save", 0, "saved")
        digest = sha256(self.file.read_bytes()).hexdigest()
        self.file.unlink()
        self.pr.update(state="closed", merge_commit_sha=MERGE, merged_at="2026-01-01T10:00:02Z")
        self.run["pull_requests"] = []
        for number, tier in ((96, "fast"), (97, "full")):
            key = f"actions/jobs/{number}/logs"
            for commit, code in ((HEAD, 1), (PREVIEW, 0)):
                self.api[key] = log(tier).replace(PREVIEW, commit)
                message = "checkout-mismatch" if code else "tree matches"
                self.invoke("--check-digest", code, message, digest)

    def test_valid_and_invalid_checkout_after_squash(self):
        self.invoke("--save", 0, "saved")
        self.pr.update(state="closed", merge_commit_sha=MERGE, merged_at="2026-01-01T10:00:02Z")
        self.run["pull_requests"] = []
        self.invoke("--check", 0, PREVIEW)
        self.api["git/commits/" + PREVIEW] = commit(PREVIEW, HEAD, BASE)
        self.invoke("--check", 1, "parents")
        self.api["git/commits/" + PREVIEW] = dict(commit(PREVIEW, BASE, HEAD), tree={"sha": HEAD})
        self.invoke("--check", 1, "tree")

    def test_two_jobs_on_a_different_preview_do_not_confirm_the_open_pr(self):
        for job, tier in ((96, "fast"), (97, "full")):
            self.api[f"actions/jobs/{job}/logs"] = log(tier).replace(PREVIEW, HEAD)
        self.invoke("--save", 1, "preview")

    def test_checkout_mode_cannot_silently_run_a_basic_comparison(self):
        output = StringIO()
        with redirect_stdout(output):
            value = probe_merge.main(["7", "42", "--reviewed", BASE, HEAD, "--checkouts"],
                                     self.api.__getitem__)
        self.assertEqual(value, 1)
        self.assertIn("--save", output.getvalue())

    def test_expired_logs_tell_the_reader_which_result_is_missing(self):
        def read(path):
            if path == "actions/jobs/97/logs":
                raise OSError("private detail")
            return self.api[path]

        output = StringIO()
        with redirect_stdout(output):
            value = probe_merge.main(["7", "42", "--reviewed", BASE, HEAD, "--checkouts",
                                      "--save", str(self.file)], read)
        self.assertEqual(value, 1)
        self.assertIn("full", output.getvalue())
        self.assertIn("97", output.getvalue())
        self.assertNotIn("private", output.getvalue())
        self.assertFalse(self.file.exists())

    def test_job_identifiers_must_not_use_fractional_values(self):
        for row in [self.run, self.jobs[0]]:
            key = "id" if row is self.run else "run_id"
            row[key] = 42.0
            self.invoke("--save", 1, "run")
            row[key] = 42

    def test_two_checkout_actions_do_not_identify_one_commit(self):
        self.api["actions/jobs/97/logs"] = log("full").replace(
            COMMAND, "##[group]Run actions/checkout@" + "2" * 40 + "\n" + STAMP + COMMAND
        )
        self.invoke("--save", 1, "full")
        self.api["actions/jobs/97/logs"] = log("full").replace(
            "Run cargo install", "Run actions/checkout@" + "2" * 40
        )
        self.invoke("--save", 1, "full")

    def test_step_times_leave_both_reports_and_the_record_unchanged(self):
        self.api["actions/jobs/97/logs"] = path_report(6)
        expected = self.invoke("--save", 0, "fast branch printed 1 passed")
        record = self.file.read_bytes()
        self.file.unlink()
        for number, times in [(96, "runner-test=56570 runner-clippy=15000 runner-fmt=575"),
                              (97, "check@#2=0 #3=0")]:
            key = f"actions/jobs/{number}/logs"
            self.api[key] = self.api[key].replace(
                "core steps report", f"core steps report\n{STAMP}Slowest steps (ms) {times}"
            )
        self.assertEqual(self.invoke("--save", 0, "fast branch printed 1 passed"), expected)
        self.assertEqual(self.file.read_bytes(), record)

    def test_reject_unexpected_step_times(self):
        prefix = "Slowest steps (ms) "
        for values in ("", "x=-1", "x=1 y=2", "x=1 /private", "x=1 y=1 z=1 w=1",
                       "x=1\n" + STAMP + prefix + "y=0", "x=1\n" + STAMP + "FAIL test",
                       "x@#0=1", "x=1 x=1", "x" * 33 + "=1", "x=1\n" + STAMP + COUNT + "/other"):
            with self.subTest(values=values):
                self.api["actions/jobs/96/logs"] = log("fast").replace(
                    "core steps report", f"core steps report\n{STAMP}{prefix}{values}"
                )
                self.invoke("--save", 1, "checkout-report")

    def test_reject_step_times_outside_the_branch(self):
        for marker in (COUNT + "/private/base", "merge-base run:", "Post job cleanup."):
            with self.subTest(marker=marker):
                self.api["actions/jobs/96/logs"] = log("fast").replace(
                    marker, "Slowest steps (ms) x=1\n" + STAMP + marker
                )
                self.invoke("--save", 1, "checkout-report")

    def test_report_only_the_build_time_printed_for_each_job(self):
        for number, name, seconds in [(96, "fast", "12.3"), (97, "full", "11.1")]:
            self.api[f"actions/jobs/{number}/logs"] = log(name).replace(
                "merge-base run:", f"merge-base build: {BASE} built in {seconds} s (harness-ci)\n{STAMP}merge-base run:"
            )
        text = self.invoke("--save", 0, "fast base build 12.3 s (harness-ci)")
        self.assertIn("full base build 11.1 s (harness-ci)", text)
        self.assertNotIn("harness-ci", self.file.read_text())

    def test_a_partial_or_unexpected_build_line_cannot_supply_a_time(self):
        for value in ("", "1.2", "1.3 ms", "-0.1 s", "1.2 s (unknown)", "1.2 s /private", "nan s"):
            with self.subTest(value=value):
                self.api["actions/jobs/96/logs"] = log("fast").replace(
                    "merge-base run:", f"merge-base build: {BASE} built in {value}\n{STAMP}merge-base run:"
                )
                self.invoke("--save", 1, "checkout-build")

    def test_a_build_line_must_precede_its_run(self):
        self.api["actions/jobs/96/logs"] = log("fast").replace(
            "##[endgroup]", f"merge-base build: {BASE} built in 1.0 s\n{STAMP}##[endgroup]"
        )
        self.invoke("--save", 1, "checkout-build")

    def test_no_invented_times_or_profiles_in_older_logs(self):
        self.api["actions/jobs/97/logs"] = log("full").replace(
            "merge-base run:", f"merge-base build: {BASE} built in 1.0 s\n{STAMP}merge-base run:"
        )
        text = self.invoke("--save", 0, "full base build 1.0 s\n")
        self.assertNotIn("fast base build", text)

    def test_repeated_build_time_does_not_count_twice(self):
        line = f"merge-base build: {BASE} built in 1.0 s (release)\n{STAMP}"
        self.api["actions/jobs/96/logs"] = log("fast").replace("merge-base run:", line * 2 + "merge-base run:")
        self.invoke("--save", 1, "checkout-build")

    def test_conflicting_build_and_run_bases_do_not_identify_a_single_revision(self):
        for commit, code in ((HEAD, 1), (BASE, 0)):
            self.api["actions/jobs/96/logs"] = log("fast").replace(
                "merge-base run:", f"merge-base build: {commit} built in 1.0 s\n{STAMP}merge-base run:"
            )
            self.invoke("--save", code, "fast")

    def test_conflicting_step_numbers_and_missing_action_revision(self):
        for first, last in ((20, 2), (2, 2), (2, None), (True, 7)):
            with self.subTest(first=first, last=last):
                self.jobs[2]["steps"][0]["number"] = first
                self.jobs[2]["steps"][1]["number"] = last
                self.invoke("--save", 1, "full")
        self.jobs[2]["steps"] = [step("Run actions/checkout@"), step("Run harness verify full --ci")]
        self.api["actions/jobs/97/logs"] = log("full").replace(CHECKOUT, "Run actions/checkout@")
        self.invoke("--save", 1, "full")

    def test_history_attempt_must_be_an_integer(self):
        self.api[HISTORY]["workflow_runs"][0]["run_attempt"] = 2.0
        self.invoke("--save", 1, "attempt")

    def test_limit_downloads_and_discard_partial_output_on_failure(self):
        for script, code in (
            ("print('x' * (8 * 1024 * 1024))", "checkout-size"),
            ("print('private detail')\nraise SystemExit(1)", "checkout-read"),
        ):
            with self.subTest(code=code):
                def read(path, program=script):
                    if path.endswith("/logs"):
                        return probe_merge.download_log([sys.executable, "-c", program])
                    return self.api[path]

                output = StringIO()
                with redirect_stdout(output):
                    value = probe_merge.main(["7", "42", "--reviewed", BASE, HEAD, "--checkouts",
                                              "--save", str(self.file)], read)
                self.assertEqual(value, 1)
                self.assertIn(code, output.getvalue())
                self.assertIn("\nhelp: ", output.getvalue())
                self.assertNotIn("private", output.getvalue())
                self.assertFalse(self.file.exists())

    def test_help_names_the_problem_and_next_action(self):
        self.api["actions/jobs/96/logs"] = log("fast").replace(BASE, HEAD)
        output = self.invoke("--save", 1, "fast")
        self.assertIn("(checkout-report)\nhelp: ", output)


if __name__ == "__main__":
    unittest.main()
