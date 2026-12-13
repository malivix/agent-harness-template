"""Compare one selected GitHub CI attempt with one pull request. Read-only GitHub access."""

import argparse
import json
import os
import re
import subprocess
from datetime import datetime
from pathlib import Path
from tempfile import NamedTemporaryFile

PR_EVENTS = ("pull_request", "pull_request_review")


def valid_sha(sha):
    return isinstance(sha, str) and re.fullmatch(r"[0-9a-f]{40}(?:[0-9a-f]{24})?", sha)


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


def check_run(run_id, pr, run):
    base, head = pr["base"], pr["head"]
    require(run["id"] == run_id and run["path"] == ".github/workflows/ci.yml"
            and run["event"] in PR_EVENTS
            and run["repository"]["full_name"] == base["repo"]["full_name"]
            and run["head_repository"]["full_name"] == head["repo"]["full_name"]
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


def check_history(read, run, pr):
    """Refuse an older success if another PR run or attempt can supersede it."""
    path = f"actions/workflows/ci.yml/runs?head_sha={run['head_sha']}&per_page=100"
    page = read(path)
    rows = page["workflow_runs"]
    require(len(rows) == page["total_count"], "Run list incomplete. Inspect all pages.")
    selected = [r for r in rows if r["id"] == run["id"]]
    require(len(selected) == 1 and outcome(selected[0]) == "success"
            and all(selected[0][key] == run[key] for key in
                    ("head_sha", "run_attempt", "run_number", "run_started_at", "event")),
            "The selected attempt changed. Read CI again.")
    check_run(run["id"], pr, selected[0])
    check_links(selected[0], pr)
    for row in rows:
        if row["event"] not in PR_EVENTS or row["id"] == run["id"]:
            continue
        require(row["run_number"] < run["run_number"] and row["status"] == "completed"
                and timestamp(row["run_started_at"]) < timestamp(run["run_started_at"]),
                "A newer or competing run exists. Inspect CI again.")


def merge_tree(read, sha, parents):
    require(valid_sha(sha), "No merge commit ID. Check the merge state.")
    commit = read(f"git/commits/{sha}")
    require(commit["sha"] == sha and [p["sha"] for p in commit["parents"]] == parents,
            "Unexpected merge parents. Compare the base and head again.")
    tree = commit["tree"]["sha"]
    require(valid_sha(tree), "Missing tree ID. Inspect the merge commit.")
    return tree


def save_record(path, record):
    """Publish a complete file once, including when two probes use the same path."""
    try:
        with NamedTemporaryFile(dir=path.parent) as temp:
            temp.write(json.dumps(record, sort_keys=True).encode() + b"\n")
            temp.flush()
            os.link(temp.name, path)
    except FileExistsError:
        raise ValueError("Record exists. Use a new file.") from None
    except OSError:
        raise ValueError("Cannot save the record. Check the directory and hard link support.") from None


def verify_record(path, record):
    try:
        saved = json.loads(path.read_bytes())
    except (OSError, ValueError):
        raise ValueError("Cannot read the record. Use the original file.") from None
    require(isinstance(saved, dict) and saved.get("tree") == record["tree"],
            "The merged tree differs from the saved tree. Compare the files.")
    require(json.dumps(saved, sort_keys=True) == json.dumps(record, sort_keys=True),
            "The saved record differs. Compare the PR, job and attempt.")


def save_or_verify_record(args, read, pr, run, job, pair):
    parents = pair if args.save else pair[:1]
    tree = merge_tree(read, pr["merge_commit_sha"], parents)
    require(type(job["id"]) is int and job["id"] > 0, "Invalid job ID. Inspect the run.")
    record = {
        "base_repo_id": pr["base"]["repo"]["id"], "head_repo_id": pr["head"]["repo"]["id"],
        "repo": pr["base"]["repo"]["full_name"], "pr": args.pr, "base": pair[0], "head": pair[1],
        "target": pr["base"]["ref"], "source": pr["head"]["repo"]["full_name"],
        "branch": pr["head"]["ref"], "tree": tree, "event": run["event"], "run": args.run,
        "attempt": run["run_attempt"], "job": job["id"], "completed": job["completed_at"],
    }
    if args.check:
        verify_record(args.check, record)
    check_history(read, run, pr)
    if args.save:
        current = read(f"pulls/{args.pr}")
        check_pr(args, current)
        require(current["merged_at"] is None and current["merge_commit_sha"] == pr["merge_commit_sha"]
                and pr_identity(current) == pr_identity(pr),
                "PR changed during collection. Repeat the review.")
        save_record(args.save, record)
        print("PR link and preview tree saved.")
    else:
        print("Saved PR link matches the job. The squash tree matches the preview.")


def compare(args, pr, run, jobs, read):
    pair = check_pr(args, pr)
    check_run(args.run, pr, run)
    job = required_job(jobs, run)
    merged = pr["merged_at"]
    require(not args.save or merged is None, "Save only while the PR is open.")
    require(not args.check or merged is not None, "The PR must be merged before comparison.")
    linked = run["pull_requests"] != []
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
    if linked:
        check_links(run, pr)
    if not timely or result != "success" or outcome(run) != "success":
        return False
    if not linked and not args.check:
        return False
    if args.save or args.check:
        save_or_verify_record(args, read, pr, run, job, pair)
    return True


def main(argv=None, read=github):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("pr", type=int)
    parser.add_argument("run", type=int)
    parser.add_argument("--reviewed", nargs=2, metavar=("BASE", "HEAD"),
                        help="full commit IDs from the independent review, required for open PRs")
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--save", type=Path, metavar="FILE", help="save the open PR link and preview tree")
    mode.add_argument("--check", type=Path, metavar="FILE", help="compare a squash with the saved record")
    args = parser.parse_args(argv)
    run_path = f"actions/runs/{args.run}"
    try:
        run = read(run_path)
        jobs = read(run_path + "/jobs?per_page=100")
        pr = read(f"pulls/{args.pr}")
        return int(not compare(args, pr, run, jobs, read))
    except (OSError, subprocess.SubprocessError):
        print("Cannot read GitHub. Verify the repository, IDs and gh access.")
    except (KeyError, TypeError, json.JSONDecodeError):
        print("Incomplete record. Inspect the GitHub response.")
    except ValueError as error:
        print(error)
    return 1


if __name__ == "__main__":
    raise SystemExit(main())
