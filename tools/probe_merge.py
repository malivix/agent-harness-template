"""Compare one selected GitHub CI attempt with one pull request. Read only."""

import argparse
from datetime import datetime
import json
import re
import subprocess


def github(path):
    raw = subprocess.check_output(
        ["gh", "api", "repos/{owner}/{repo}/" + path], timeout=20, stderr=subprocess.PIPE)
    return json.loads(raw)


def require(ok, message):
    if not ok:
        raise ValueError(message)


def timestamp(value):
    require(isinstance(value, str), "Missing time. Inspect the job and merge records.")
    try:
        return datetime.strptime(value, "%Y-%m-%dT%H:%M:%SZ")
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
    require(job["run_id"] == run["id"] and job["head_sha"] == run["head_sha"]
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
    valid = all(re.fullmatch(r"[0-9a-f]{40}(?:[0-9a-f]{24})?", sha) for sha in pair)
    require(pr["number"] == args.pr and valid, "Invalid PR or commit. Get the PR again.")
    merged = pr["merged_at"]
    if merged is None:
        require(pr["state"] == "open", "PR closed without a merge.")
        require(pr["draft"] is False, "PR is a draft. Finish the review first.")
        require(args.reviewed == pair, "Compare the independent review with the current base and head.")
    else:
        require(pr["state"] == "closed", "Inconsistent PR state. Read the PR again.")

    return pair


def check_run(args, pr, run):
    base, head = pr["base"], pr["head"]
    require(run["id"] == args.run and run["path"] == ".github/workflows/ci.yml"
            and run["event"] in ("pull_request", "pull_request_review")
            and run["repository"]["full_name"] == base["repo"]["full_name"]
            and run["head_repository"]["full_name"] == head["repo"]["full_name"]
            and run["head_branch"] == head["ref"] and run["head_sha"] == head["sha"],
            "Different run. Select PR CI on this head.")


def compare(args, pr, run, jobs):
    pair = check_pr(args, pr)
    check_run(args, pr, run)
    job = required_job(jobs, run)
    merged = pr["merged_at"]
    linked = any(p["number"] == args.pr and [p["base"]["sha"], p["head"]["sha"]] == pair
                 for p in run["pull_requests"])
    result = outcome(job)
    details = [f"PR {args.pr}", f"run {args.run} attempt {run['run_attempt']} {outcome(run)}",
               f"required {result}"]
    if not linked:
        details.append("no matching PR link in the run")
    timely = True
    if job["status"] == "completed":
        finished = timestamp(job["completed_at"])
        if merged is not None:
            seconds = int((finished - timestamp(merged)).total_seconds())
            timely = seconds < 0
            if seconds:
                order = "before" if timely else "after"
                details.append(f"{abs(seconds)} s {order} merge")
            else:
                details.append("same second as merge")
    print(", ".join(details))
    return linked and timely and result == "success" and outcome(run) == "success"


def main(argv=None, read=github):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("pr", type=int)
    parser.add_argument("run", type=int)
    parser.add_argument("--reviewed", nargs=2, metavar=("BASE", "HEAD"),
                        help="full commit IDs from the independent review of an open PR")
    args = parser.parse_args(argv)
    run_path = f"actions/runs/{args.run}"
    try:
        run = read(run_path)
        jobs = read(run_path + "/jobs?per_page=100")
        pr = read(f"pulls/{args.pr}")
        return int(not compare(args, pr, run, jobs))
    except (OSError, subprocess.SubprocessError):
        print("Cannot read GitHub. Verify the repository, IDs and gh access.")
    except (KeyError, TypeError, json.JSONDecodeError):
        print("Incomplete record. Inspect the GitHub response.")
    except ValueError as error:
        print(error)
    return 1


if __name__ == "__main__":
    raise SystemExit(main())
