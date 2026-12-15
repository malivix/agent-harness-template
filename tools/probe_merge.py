"""Compare one selected GitHub CI attempt with one pull request. Read-only GitHub access."""

import argparse
import json
import os
import re
import stat
import subprocess
import sys
from datetime import datetime, timezone
from hashlib import sha256
from pathlib import Path
from tempfile import NamedTemporaryFile
from typing import NamedTuple

if __package__:
    from .bounded_output import OutputTooLarge, read_output
    from .ci_checkouts import CheckoutError, Runner, download_log, read_job
else:
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    from bounded_output import OutputTooLarge, read_output
    from ci_checkouts import CheckoutError, Runner, download_log, read_job

PR_EVENTS = ("pull_request", "pull_request_review")
RECORD_BYTES = 64 * 1024
RESPONSE_BYTES = 8 * 1024 * 1024
READ_SECONDS = 20


class RecordError(ValueError):
    def __init__(self, code, problem, remedy):
        super().__init__(f"{problem} (record-{code})\nhelp: {remedy}")


def unique_fields(pairs):
    fields = dict(pairs)
    if len(fields) != len(pairs):
        raise RecordError("duplicate", "repeated JSON field", "get the original record or response")
    return fields


def reject_constant(_):
    raise RecordError("json", "invalid JSON number", "get the original record or response")


def decode_record(data):
    try:
        record = json.loads(data, object_pairs_hook=unique_fields, parse_constant=reject_constant)
    except RecordError:
        raise
    except (ValueError, RecursionError):
        record = None
    if not isinstance(record, dict):
        raise RecordError("json", "invalid JSON object", "check the original record or response")
    return record


def read_response(args):
    try:
        return decode_record(read_output(args, RESPONSE_BYTES, READ_SECONDS))
    except OutputTooLarge:
        raise RecordError("response", "GitHub response exceeds `8 MiB`",
                          "inspect the complete response separately") from None


def valid_sha(sha):
    return isinstance(sha, str) and re.fullmatch(r"[0-9a-f]{40}(?:[0-9a-f]{24})?", sha)


def github(path):
    args = ["gh", "api", "repos/{owner}/{repo}/" + path]
    if path.endswith("/logs"):
        return download_log([*args, "--allow-escape-sequences"])
    return read_response(args)


def require(ok, message):
    if not ok:
        raise ValueError(message)


def timestamp(value):
    require(isinstance(value, str), "Missing time. Inspect the job and merge records.")
    try:
        return datetime.strptime(value, "%Y-%m-%dT%H:%M:%SZ").replace(tzinfo=timezone.utc)
    except ValueError:
        raise ValueError("Invalid time. Get the UTC records again.") from None


def required_job(jobs, run):
    attempt = run["run_attempt"]
    require(type(attempt) is int and attempt > 0, "Invalid run attempt. Read the run again.")
    rows = jobs["jobs"]
    require(len(rows) == jobs["total_count"], "Incomplete job list. Inspect all pages.")
    matches = [row for row in rows if row["name"] == "required"]
    require(len(matches) == 1, "Expected one required job. Inspect the workflow.")
    job = matches[0]
    require(type(job["run_id"]) is int and job["run_id"] == run["id"] and job["head_sha"] == run["head_sha"]
            and type(job["run_attempt"]) is int and job["run_attempt"] == attempt,
            "Different job or attempt. Read the run again.")
    return job


def outcome(record):
    if record["status"] != "completed":
        return "unfinished"
    result = record["conclusion"]
    known = ("action_required", "cancelled", "failure", "neutral",
             "skipped", "stale", "success", "timed_out")
    return result if result in known else "unknown"


def check_pr(args, pr):
    base, head = pr["base"], pr["head"]
    pair = [base["sha"], head["sha"]]
    valid = all(map(valid_sha, pair))
    number, _, _ = pr_identity(pr)
    require(number == args.pr and valid, "Invalid PR or commit. Get the PR again.")
    merged = pr["merged_at"]
    if merged is None:
        require(pr["state"] == "open", "PR closed without a merge.")
        require(pr["draft"] is False, "PR is a draft. Finish the review first.")
    else:
        require(pr["state"] == "closed", "Inconsistent PR state. Read the PR again.")

    if merged is None or args.reviewed:
        require(args.reviewed == pair, "Compare the independent review with the current base and head.")
    return pair


def same_repository(actual, expected):
    return (isinstance(actual, dict) and type(actual.get("id")) is int
            and actual["id"] == expected["id"] and actual.get("full_name") == expected["full_name"]
            and isinstance(expected["full_name"], str) and bool(expected["full_name"].strip()))


def check_run(run_id, pr, run):
    base, head = pr["base"], pr["head"]
    require(type(run["id"]) is int and run["id"] == run_id and run_id > 0
            and run["path"] == ".github/workflows/ci.yml"
            and run["event"] in PR_EVENTS
            and same_repository(run["repository"], base["repo"])
            and same_repository(run["head_repository"], head["repo"])
            and run["head_branch"] == head["ref"] and run["head_sha"] == head["sha"],
            "Different run. Select PR CI on this head.")


def pr_identity(pr):
    def branch(side):
        repo, ref = side["repo"]["id"], side["ref"]
        require(type(repo) is int and repo > 0 and isinstance(ref, str) and ref.strip(),
                "pr-link-branch invalid PR link. Check the repository ID and branch name")
        return repo, ref, side["sha"]

    require(type(pr["number"]) is int and pr["number"] > 0,
            "pr-link-number invalid PR link. Check the pull request number")
    return pr["number"], branch(pr["base"]), branch(pr["head"])


def check_links(run, pr):
    links = run["pull_requests"]
    if links == [] and pr["merged_at"] is not None:
        return
    require(len(links) == 1 and pr_identity(links[0]) == pr_identity(pr),
            "pr-link-conflict conflicting PR link. Compare both repositories, branches and commits")


def workflow_history(read, head):
    """Validate the complete page on both the initial lookup and the final check."""
    path = f"actions/workflows/ci.yml/runs?head_sha={head}&per_page=100"
    page = read(path)
    rows = page["workflow_runs"]
    require(isinstance(rows, list) and type(page["total_count"]) is int and len(rows) == page["total_count"],
            "Run list incomplete. Inspect all pages.")
    remedy = "inspect the CI runs for this head"
    if any(not isinstance(row["event"], str) or not re.fullmatch(r"[a-z][a-z0-9_]*", row["event"])
           for row in rows):
        raise RecordError("selection", "invalid workflow event", remedy)
    for key in ("id", "run_number"):
        values = [row[key] for row in rows]
        if any(type(n) is not int or n <= 0 for n in values):
            raise RecordError("selection", "invalid run identity", remedy)
        if len(set(values)) != len(values):
            raise RecordError("selection", "ambiguous workflow runs", remedy)
    return [row for row in rows if row["event"] in PR_EVENTS]


def select_run(read, pr):
    """Choose by workflow order before looking at results. Never search for a green run."""
    rows = workflow_history(read, pr["head"]["sha"])
    remedy = "inspect the CI runs for this head"
    if not rows:
        raise RecordError("selection", "no PR run for this head", remedy)
    latest = max(rows, key=lambda row: row["run_number"])
    if outcome(latest) != "success":
        raise RecordError("selection", "latest PR run unfinished or unsuccessful", remedy)
    run = read(f"actions/runs/{latest['id']}")
    check_run(latest["id"], pr, run)
    check_selection(rows, run, pr)
    return run


def check_selection(rows, run, pr):
    """Reject competing runs and report whether history still links the PR."""
    selected = [r for r in rows if r["id"] == run["id"]]
    require(len(selected) == 1 and outcome(selected[0]) == "success"
            and type(run["run_number"]) is int
            and type(selected[0]["run_attempt"]) is int
            and all(selected[0][key] == run[key] for key in
                    ("head_sha", "run_attempt", "run_number", "run_started_at", "event")),
            "The selected attempt changed. Read CI again.")
    check_run(run["id"], pr, selected[0])
    check_links(selected[0], pr)
    for row in rows:
        if row["id"] == run["id"]:
            continue
        require(row["run_number"] < run["run_number"] and row["status"] == "completed"
                and timestamp(row["run_started_at"]) < timestamp(run["run_started_at"]),
                "A newer or competing run exists. Inspect CI again.")
    return bool(selected[0]["pull_requests"])


def merge_tree(read, sha, parents):
    require(valid_sha(sha), "No merge commit ID. Check the merge state.")
    commit = read(f"git/commits/{sha}")
    require(commit["sha"] == sha and [p["sha"] for p in commit["parents"]] == parents,
            "Unexpected merge parents. Compare the base and head again.")
    tree = commit["tree"]["sha"]
    require(valid_sha(tree), "Missing tree ID. Inspect the merge commit.")
    return tree


def check_size(data):
    if len(data) > RECORD_BYTES:
        raise RecordError("size", "record exceeds `64 KiB`", "check the original record and branch names")
    return data


def record_bytes(record):
    """Preserve the exact JSON encoding used for existing records, including the final LF."""
    return check_size(json.dumps(record, sort_keys=True).encode() + b"\n")


def save_record(path, record):
    """Publish a complete file once, including when two probes use the same path."""
    data = record_bytes(record)
    try:
        with NamedTemporaryFile(dir=path.parent) as temp:
            temp.write(data)
            temp.flush()
            os.link(temp.name, path)
        return sha256(data).hexdigest()
    except FileExistsError:
        raise ValueError("Record exists. Use a new file.") from None
    except OSError:
        raise ValueError("Cannot save the record. Check the directory and hard link support.") from None


def open_input(path, flags):
    return os.open(path, flags | getattr(os, "O_NONBLOCK", 0))


def verify_record(path, record):
    try:
        with open(path, "rb", opener=open_input) as stream:
            if not stat.S_ISREG(os.fstat(stream.fileno()).st_mode):
                raise RecordError("file", "invalid record type", "use the original regular file")
            saved = decode_record(check_size(stream.read(RECORD_BYTES + 1)))
    except OSError:
        raise RecordError("read", "cannot read the record", "use the original file") from None
    require(saved.get("tree") == record["tree"],
            "The merged tree differs from the saved tree. Compare the files.")
    if "full_protected_sha256" in record and "full_protected_sha256" not in saved:
        raise RecordError("notices", "the saved record differs and lacks the protected-diff digest",
                          "inspect the original review and full job. Leave the record unchanged")
    require(saved.keys() == record.keys() and all(
        type(saved[key]) is type(value) and saved[key] == value for key, value in record.items()
    ), "The saved record differs. Compare the PR, job and attempt.")


class Attempt(NamedTuple):
    run: dict
    jobs: list
    required: dict
    runner: Runner


def tier_job(attempt, tier):
    matches = [job for job in attempt.jobs if job["name"] == tier]
    if len(matches) != 1:
        raise CheckoutError("job", f"expected one `{tier}` job", "inspect the jobs for this attempt")
    job = matches[0]
    job_id = job["id"]
    if type(job_id) is not int or job_id <= 0 or sum(row["id"] == job_id for row in attempt.jobs) != 1:
        raise CheckoutError("job-id", f"invalid or repeated `{tier}` job ID", "read the run again")
    if (type(job["run_attempt"]) is not int or type(job["run_id"]) is not int
            or any(job[k] != attempt.required[k] for k in ("run_id", "head_sha", "run_attempt"))):
        raise CheckoutError("attempt", f"different `{tier}` job or attempt", "read the run again")
    if outcome(job) != "success" or timestamp(job["completed_at"]) > timestamp(attempt.required["completed_at"]):
        raise CheckoutError("late", f"missing or late `{tier}` success", "compare the job with `required`")
    return job


def compare_checkouts(read, attempt, pr, pair, tree):
    reports = {}
    for tier in ("fast", "full"):
        job = tier_job(attempt, tier)
        try:
            log = read(f"actions/jobs/{job['id']}/logs")
        except (OSError, subprocess.SubprocessError, KeyError):
            raise CheckoutError("read", f"cannot read `{tier}` job `{job['id']}`",
                                "check log access and retention") from None
        reports[tier] = read_job(log, tier, job["steps"], pair[0], attempt.runner)
    preview = reports["fast"].checkout
    if reports["full"].checkout != preview:
        raise CheckoutError("mismatch", "different checkout commits", "compare both job logs")
    if pr["merged_at"] is None:
        if preview != pr["merge_commit_sha"]:
            raise CheckoutError("preview", "different checkout", "check the current preview")
    elif merge_tree(read, preview, pair) != tree:
        raise CheckoutError("tree", "the checkout tree differs from the squash", "compare both trees")
    print(f"CI checkout for fast and full {preview}")
    return describe_reports(reports)


def describe_reports(reports):
    """Bind available branch or installed results. Leave older records unchanged."""
    digests = {}
    print("Printed passes include REPORT. Totals cannot identify individual steps.")
    for tier, report in reports.items():
        if report.build is not None:
            print(f"{tier} base build {report.build}")
        if report.base is None:
            print(f"{tier} installed printed {report.branch}")
        else:
            print(f"{tier} base printed {report.base}")
            print(f"{tier} branch printed {report.branch}")
        if report.results is None:
            print(f"{tier} rows unavailable")
        else:
            print(f"{tier} rows {report.results.counts}")
            digests[f"{tier}_steps_sha256"] = report.results.digest
        if report.protected is not None:
            notices = report.protected
            print(f"{tier} protected-diff findings={notices.findings} shown={notices.shown}")
            digests[f"{tier}_protected_sha256"] = notices.digest
    return digests


def save_or_verify_record(args, read, pr, attempt, pair):
    run, job = attempt.run, attempt.required
    parents = pair if args.save else pair[:1]
    tree = merge_tree(read, pr["merge_commit_sha"], parents)
    record = {
        "base_repo_id": pr["base"]["repo"]["id"], "head_repo_id": pr["head"]["repo"]["id"],
        "repo": pr["base"]["repo"]["full_name"], "pr": args.pr, "base": pair[0], "head": pair[1],
        "target": pr["base"]["ref"], "source": pr["head"]["repo"]["full_name"],
        "branch": pr["head"]["ref"], "tree": tree, "event": run["event"], "run": args.run,
        "attempt": run["run_attempt"], "job": job["id"], "completed": job["completed_at"],
    }
    if attempt.runner is Runner.INSTALLED:
        record["runner"] = attempt.runner.value
    if args.checkouts or attempt.runner is Runner.INSTALLED:
        record.update(compare_checkouts(read, attempt, pr, pair, tree))
    if args.check:
        verify_record(args.check, record)
    if args.check_digest is not None and sha256(record_bytes(record)).hexdigest() != args.check_digest:
        raise RecordError("digest", "the merged record differs from the saved digest",
                          "compare the original record with the pull request, job and squash")
    check_selection(workflow_history(read, pair[1]), run, pr)
    if args.save:
        current = read(f"pulls/{args.pr}")
        check_pr(args, current)
        require(current["merged_at"] is None and current["merge_commit_sha"] == pr["merge_commit_sha"]
                and pr_identity(current) == pr_identity(pr),
                "PR changed during collection. Repeat the review.")
        digest = save_record(args.save, record)
        print("PR link and preview tree saved.")
        print(f"Record SHA-256 {digest}")
    else:
        print("Saved PR link matches the job. The squash tree matches the preview.")


def audit_merged(read, attempt, pr, pair, is_linked, is_timely):
    tree = merge_tree(read, pr["merge_commit_sha"], pair[:1])
    compare_checkouts(read, attempt, pr, pair, tree)
    is_history_linked = check_selection(workflow_history(read, pair[1]), attempt.run, pr)
    print("The checkout tree matches the squash. No pre-merge record checked.")
    if not is_timely:
        raise RecordError("time", "`required` did not finish before merge",
                          "inspect the push and the merge time")
    if not is_linked:
        raise RecordError("run-link", "no matching PR link in the run",
                          "use the original pre-merge record if available")
    if not is_history_linked:
        raise RecordError("history-link", "no matching PR link in the run history",
                          "use the original pre-merge record if available")


def compare(args, pr, run, jobs, read):
    merged = pr["merged_at"]
    if args.audit_merged and merged is None:
        raise RecordError("open", "the PR must be merged before this audit",
                          "select a completed squash")
    is_checking = args.check is not None or args.check_digest is not None
    require(not is_checking or merged is not None, "The PR must be merged before comparison.")
    pair = check_pr(args, pr)
    check_run(args.run, pr, run)
    job = required_job(jobs, run)
    require(not args.save or merged is None, "Save only while the PR is open.")
    is_linked = run["pull_requests"] != []
    result = outcome(job)
    details = [f"PR {args.pr}", f"run {args.run} attempt {run['run_attempt']} {outcome(run)}",
               f"required {result}"]
    if not is_linked:
        details.append("no matching PR link in the run")
    is_timely = True
    if job["status"] == "completed":
        finished = timestamp(job["completed_at"])
        if merged is not None:
            seconds = int((finished - timestamp(merged)).total_seconds())
            is_timely = seconds < 0
            if seconds:
                order = "before" if is_timely else "after"
                details.append(f"{abs(seconds)} s {order} merge")
            else:
                details.append("same second as merge")
    print(", ".join(details))
    if is_linked:
        check_links(run, pr)
    if result != "success" or outcome(run) != "success":
        if args.audit_merged:
            raise RecordError("result", "the run or `required` job did not succeed",
                              "inspect the selected attempt")
        return False
    if (args.save or is_checking or args.audit_merged) and (type(job["id"]) is not int or job["id"] <= 0):
        raise RecordError("job", "invalid job ID", "inspect the run")
    attempt = Attempt(run, jobs["jobs"], job, args.runner)
    if args.audit_merged:
        audit_merged(read, attempt, pr, pair, is_linked, is_timely)
        return True
    if not is_timely or (not is_linked and not is_checking):
        return False
    if args.save or is_checking:
        save_or_verify_record(args, read, pr, attempt, pair)
    return True


def main(argv=None, read=github):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("pr", type=int)
    parser.add_argument("run", type=int, nargs="?",
                        help="CI run ID. Omit for the latest PR run with both checkout logs")
    parser.add_argument("--reviewed", nargs=2, metavar=("BASE", "HEAD"),
                        help="full commit IDs from the independent review, required for open PRs")
    parser.add_argument("--checkouts", action="store_true",
                        help="also compare the fast and full checkout logs in any record mode")
    parser.add_argument("--installed", dest="runner", action="store_const",
                        const=Runner.INSTALLED, default=Runner.SOURCE,
                        help="read both installed runner jobs with a record or merged audit")
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--audit-merged", action="store_true",
                      help="compare both checkout logs with a squash without a saved record")
    mode.add_argument("--save", type=Path, metavar="FILE", help="save the open PR link and preview tree")
    mode.add_argument("--check", type=Path, metavar="FILE", help="compare a squash with the saved record")
    mode.add_argument("--check-digest", metavar="SHA256",
                      help="compare a squash with the trusted digest printed by --save before merge")
    args = parser.parse_args(argv)
    try:
        if args.check_digest is not None and not re.fullmatch(r"[a-f0-9]{64}", args.check_digest):
            raise RecordError("format", "invalid record digest",
                              "use the 64 lowercase hexadecimal digits from `--save`")
        if args.runner is Runner.INSTALLED and not (
            args.save or args.check or args.check_digest or args.audit_merged
        ):
            raise CheckoutError("mode", "missing record or audit option",
                                "use `--installed` with a record or `--audit-merged`")
        if args.checkouts and not (args.save or args.check or args.check_digest):
            raise CheckoutError("mode", "missing record option",
                                "use `--checkouts` with `--save`, `--check` or `--check-digest`")
        selecting = args.run is None
        if selecting:
            if not (args.checkouts or args.runner is Runner.INSTALLED or args.audit_merged):
                raise RecordError("selection", "missing run ID",
                                  "supply the ID or compare both checkout logs")
            pr = read(f"pulls/{args.pr}")
            check_pr(args, pr)
            run = select_run(read, pr)
            args.run = run["id"]
        else:
            run = read(f"actions/runs/{args.run}")
        jobs = read(f"actions/runs/{args.run}/jobs?per_page=100")
        if not selecting:
            pr = read(f"pulls/{args.pr}")
        return int(not compare(args, pr, run, jobs, read))
    except (OSError, subprocess.SubprocessError):
        print("Cannot read GitHub. Verify the repository, IDs and gh access.")
    except (KeyError, TypeError, json.JSONDecodeError):
        print("Incomplete record. Inspect the GitHub response.")
    except ValueError as error:
        if args.audit_merged and not isinstance(error, (RecordError, CheckoutError)):
            problem = "cannot confirm this squash. " + str(error).rstrip(".")
            error = RecordError("comparison", problem, "compare the PR and run again")
        print(error)
    return 1


if __name__ == "__main__":
    raise SystemExit(main())
