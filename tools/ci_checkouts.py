"""Read the checkout and printed totals from this project's hosted Linux CI jobs."""

import os
import re
import selectors
import subprocess
from time import monotonic

# Local resource limits for this optional reader. Never infer a pass from a prefix.
LOG_BYTES = 8 * 1024 * 1024
CHUNK_BYTES = 64 * 1024
READ_SECONDS = 20


class CheckoutError(ValueError):
    """Report a stable reason without echoing any lines from a CI log."""

    def __init__(self, code, problem, remedy="inspect the checkout and verification steps in the job log"):
        super().__init__(f"{problem} (checkout-{code})\nhelp: {remedy}")


def download_log(args):
    """Read a bounded pipe. The same deadline covers silence, output and process exit."""
    end = monotonic() + READ_SECONDS
    data = bytearray()
    with selectors.DefaultSelector() as selector, subprocess.Popen(
        args, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL
    ) as process:
        try:
            selector.register(process.stdout, selectors.EVENT_READ)
            while True:
                left = end - monotonic()
                if left <= 0 or not selector.select(left):
                    raise subprocess.TimeoutExpired(args, READ_SECONDS)
                part = os.read(process.stdout.fileno(), min(CHUNK_BYTES, LOG_BYTES + 1 - len(data)))
                if not part:
                    break
                data.extend(part)
                if len(data) > LOG_BYTES:
                    raise CheckoutError("size", f"job log exceeds `{LOG_BYTES}` bytes",
                                        "inspect the complete job separately")
            if process.wait(timeout=end - monotonic()):
                raise subprocess.CalledProcessError(process.returncode, args)
        finally:
            if process.poll() is None:
                process.kill()
    return data.decode("utf-8", errors="replace")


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
        raise CheckoutError("steps", f"incomplete `{tier}` steps")
    actions = [step for step in steps if step["name"].startswith("Run actions/checkout@")]
    checks = [step for step in steps if step["name"] == f"Run harness verify {tier} --ci"]
    if (len(actions) != 1 or len(checks) != 1 or steps.index(actions[0]) >= steps.index(checks[0])
            or any(step["status"] != "completed" or step["conclusion"] != "success"
                   for step in actions + checks)):
        raise CheckoutError("steps", f"expected one successful checkout before `{tier}` verification")
    action, check = actions[0], checks[0]
    if not action["name"].partition("@")[2].strip():
        raise CheckoutError("revision", f"missing `{tier}` checkout revision")
    if "number" in action or "number" in check:
        first, last = action.get("number"), check.get("number")
        if type(first) is not int or type(last) is not int or not 0 < first < last:
            raise CheckoutError("order", f"conflicting `{tier}` step numbers")
    return action["name"], check["name"]


def position(lines, marker, tier):
    matches = [i for i, line in enumerate(lines) if line == marker]
    if len(matches) != 1:
        raise CheckoutError("marker", f"missing or ambiguous `{tier}` step")
    return matches[0]


def read_job(log, tier, steps, base):
    """Match the Git output only inside checkout. Never print raw log text."""
    if not isinstance(log, str) or not log:
        raise CheckoutError("read", f"missing `{tier}` log")
    action, check = step_names(tier, steps)
    lines = [line[stamp.end():] if (stamp := STAMP.match(line)) else "" for line in log.splitlines()]
    if sum(line.startswith("##[group]Run actions/checkout@") for line in lines) != 1:
        raise CheckoutError("action", f"expected one `{tier}` checkout")
    start = position(lines, "##[group]" + action, tier)
    command = position(lines, COMMAND, tier)
    verify = position(lines, "##[group]" + check, tier)
    cleanup = position(lines, "Post job cleanup.", tier)
    if not start < command < command + 1 < verify < cleanup or any(
        line.startswith("##[group]Run ") for line in lines[start + 1:command + 1]
    ):
        raise CheckoutError("order", f"unexpected `{tier}` step order")
    commit = lines[command + 1]
    if not re.fullmatch(r"[a-f0-9]{40}(?:[a-f0-9]{24})?", commit):
        raise CheckoutError("commit", f"missing `{tier}` checkout commit")
    return commit, *summaries(lines[verify + 1:cleanup], tier, base)


def summaries(report, tier, base):
    """Match the two final summaries to their headers and reject extra results."""
    builds = [line for line in report if line.startswith("merge-base build:")]
    if builds and (len(builds) != 1 or not builds[0].startswith(f"merge-base build: {base} built in ")):
        raise CheckoutError("build", f"different `{tier}` merge-base build")
    markers = ("merge-base run:", "branch run:", "##[group]Run ")
    headers = [line for line in report if line.startswith(markers)]
    if (headers != ["merge-base run: " + base, BRANCH] or len(report) < 4
            or report[-4::2] != headers or sum(" skipped. Logs: " in line for line in report) != 2):
        raise CheckoutError("report", f"unexpected `{tier}` report")
    first, second = SUMMARY.fullmatch(report[-3]), SUMMARY.fullmatch(report[-1])
    if not first or not second or first[2] == second[2]:
        raise CheckoutError("summary", f"missing or conflicting `{tier}` results")
    return first[1], second[1]
