"""Read the checkout and printed totals from this project's hosted Linux CI jobs."""

import re

STAMP = re.compile(r"^[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}\.[0-9]+Z ")
COMMAND = "[command]/usr/bin/git log -1 --format=%H"
BRANCH = "branch run: the branch's own steps gate; core steps report"
SUMMARY = re.compile(
    r"([0-9]+ passed, 0 failed, 0 unknown, [0-9]+ deferred, [0-9]+ skipped)\. Logs: (.+)"
)


def step_names(tier, steps):
    if not isinstance(steps, list) or not all(
        isinstance(step, dict) and isinstance(step.get("name"), str) for step in steps
    ):
        raise ValueError(f"Incomplete {tier} steps. Inspect the job.")
    actions = [step for step in steps if step["name"].startswith("Run actions/checkout@")]
    checks = [step for step in steps if step["name"] == f"Run harness verify {tier} --ci"]
    if (len(actions) != 1 or len(checks) != 1 or steps.index(actions[0]) >= steps.index(checks[0])
            or any(step["status"] != "completed" or step["conclusion"] != "success"
                   for step in actions + checks)):
        raise ValueError(f"Expected one successful checkout before {tier} verification. Inspect the job.")
    return actions[0]["name"], checks[0]["name"]


def position(lines, marker, tier):
    matches = [i for i, line in enumerate(lines) if line == marker]
    if len(matches) != 1:
        raise ValueError(f"Missing or ambiguous {tier} step. Inspect the job log.")
    return matches[0]


def read_job(log, tier, steps, base):
    """Match the Git output only inside checkout. Never print raw log text."""
    if not isinstance(log, str) or not log:
        raise ValueError(f"Missing {tier} log. Check access to the completed job.")
    action, check = step_names(tier, steps)
    lines = [line[stamp.end():] if (stamp := STAMP.match(line)) else "" for line in log.splitlines()]
    if sum(line.startswith("##[group]Run actions/checkout@") for line in lines) != 1:
        raise ValueError(f"Expected one {tier} checkout. Inspect the job log.")
    start = position(lines, "##[group]" + action, tier)
    command = position(lines, COMMAND, tier)
    verify = position(lines, "##[group]" + check, tier)
    cleanup = position(lines, "Post job cleanup.", tier)
    if not start < command < command + 1 < verify < cleanup or any(
        line.startswith("##[group]Run ") for line in lines[start + 1:command + 1]
    ):
        raise ValueError(f"Unexpected {tier} step order. Inspect the checkout log.")
    commit = lines[command + 1]
    if not re.fullmatch(r"[a-f0-9]{40}(?:[a-f0-9]{24})?", commit):
        raise ValueError(f"Missing {tier} checkout commit. Inspect the log.")
    return commit, *summaries(lines[verify + 1:cleanup], tier, base)


def summaries(report, tier, base):
    """Match the two final summaries to their headers and reject extra results."""
    builds = [line for line in report if line.startswith("merge-base build:")]
    if builds and (len(builds) != 1 or not builds[0].startswith(f"merge-base build: {base} built in ")):
        raise ValueError(f"Different {tier} merge-base build. Compare the build and run commits.")
    markers = ("merge-base run:", "branch run:", "##[group]Run ")
    headers = [line for line in report if line.startswith(markers)]
    if (headers != ["merge-base run: " + base, BRANCH] or len(report) < 4
            or report[-4::2] != headers or sum(" skipped. Logs: " in line for line in report) != 2):
        raise ValueError(f"Unexpected {tier} report. Check the merge base and both summaries.")
    first, second = SUMMARY.fullmatch(report[-3]), SUMMARY.fullmatch(report[-1])
    if not first or not second or first[2] == second[2]:
        raise ValueError(f"Missing or conflicting {tier} results. Inspect both summaries.")
    return first[1], second[1]
