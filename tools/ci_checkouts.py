"""Read the checkout and printed totals from Linux CI jobs."""

from __future__ import annotations

import re
from collections import Counter
from enum import Enum
from hashlib import sha256
from typing import NamedTuple

if __package__:
    from .bounded_output import OutputTooLarge, read_output
else:
    from bounded_output import OutputTooLarge, read_output

# Local resource limits for this optional reader. Never infer a pass from a prefix.
LOG_BYTES = 8 * 1024 * 1024
READ_SECONDS = 20


class CheckoutError(ValueError):
    """Report a stable reason without echoing any lines from a CI log."""

    def __init__(self, code, problem, remedy="inspect the checkout and verification steps in the job log"):
        super().__init__(f"{problem} (checkout-{code})\nhelp: {remedy}")


def download_log(args):
    try:
        data = read_output(args, LOG_BYTES, READ_SECONDS)
    except OutputTooLarge:
        raise CheckoutError("size", f"job log exceeds `{LOG_BYTES}` bytes",
                            "inspect the complete job separately") from None
    return data.decode("utf-8", errors="replace")


STAMP = re.compile(r"^[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}\.[0-9]+Z ")
COMMAND = "[command]/usr/bin/git log -1 --format=%H"
BRANCH = "branch run: the branch's own steps gate; core steps report"
INSTALLED = "installed runner: core steps run from the default-branch gates file in the branch pass"
SUMMARY = re.compile(
    r"([0-9]+ passed, 0 failed, 0 unknown, [0-9]+ deferred, [0-9]+ skipped)\. Logs: (.+)"
)


class Runner(Enum):
    SOURCE = "source"
    INSTALLED = "installed"


class StepResults(NamedTuple):
    counts: str
    digest: str


class Status(Enum):
    PASS = "PASS"
    REPORT = "REPORT"
    REPORT_PASS = "REPORT-PASS"
    REPORT_FAIL = "REPORT-FAIL"
    REPORT_UNKNOWN = "REPORT-UNKNOWN"
    REPORT_DEFER = "REPORT-DEFER"
    REPORT_SKIP = "REPORT-SKIP"
    SKIP = "SKIP"
    GATE_DIFF = "GATE-DIFF"


STEP_PREFIX = "Step results v1 "
COUNTED_PREFIX = "Step results v2 "
PRINTED_PASSES = (Status.PASS, Status.REPORT, Status.REPORT_PASS, Status.REPORT_FAIL,
                  Status.REPORT_UNKNOWN, Status.REPORT_DEFER, Status.REPORT_SKIP)
# Display budget only. The runner omits a long line rather than printing a prefix.
STEP_BYTES = 4096


def matches_label(label, position):
    """Match the configured ID, a unit alias or a long ID alias."""
    match = re.fullmatch(rf"([a-z0-9]+(?:-[a-z0-9]+)*)(?:@{position})?|{position}", label)
    return match is not None and len(match[1] or "") <= 32


def read_step_results(report, tier):
    """Check one optional line against the last pass. Keep IDs out of the output."""
    markers = [i for i, line in enumerate(report) if line.startswith("Step results")]
    if not markers:
        return report, None
    error = CheckoutError("rows", f"unexpected `{tier}` step results")
    if len(report) < 2 or markers != [len(report) - 2]:
        raise error
    line = report[-2]
    has_counts = line.startswith(COUNTED_PREFIX)
    prefix = COUNTED_PREFIX if has_counts else STEP_PREFIX
    if len(line) > STEP_BYTES or not line.startswith(prefix):
        raise error
    seen = set()
    counts = Counter()
    findings = 0
    for index, field in enumerate(line[len(prefix):].split(" "), 1):
        raw, _, label = field.partition("=")
        if has_counts and (raw == "REPORT" or raw.startswith("REPORT:")):
            match = re.fullmatch(r"REPORT:(0|[1-9][0-9]{0,19})", raw)
            if not match or int(match[1]) >= 2**64:
                raise error
            findings += int(match[1])
            raw = "REPORT"
        try:
            kind = Status(raw)
        except ValueError:
            raise error from None
        key = (kind is Status.GATE_DIFF, label)
        if key in seen or not matches_label(label, f"#{index}"):
            raise error
        seen.add(key)
        counts[kind] += 1
    if has_counts and not counts[Status.REPORT]:
        raise error
    passed = sum(counts[kind] for kind in PRINTED_PASSES)
    total = f"{passed} passed, 0 failed, 0 unknown, 0 deferred, {counts[Status.SKIP]} skipped. Logs: "
    if not report[-1].startswith(total):
        raise error
    summary = " ".join(f"{kind.value}={counts[kind]}" for kind in Status if counts[kind])
    if counts[Status.REPORT]:
        summary += f" report-findings={findings if has_counts else 'unavailable'}"
    return report[:-2] + report[-1:], StepResults(summary, sha256(line.encode()).hexdigest())


class ProtectedDiff(NamedTuple):
    findings: int
    shown: int
    digest: str


class JobReport(NamedTuple):
    checkout: str
    base: str | None
    branch: str
    build: str | None
    protected: ProtectedDiff | None
    results: StepResults | None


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


def read_job(log, tier, steps, base, runner=Runner.SOURCE):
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
    report, results = read_step_results(lines[verify + 1:cleanup], tier)
    if runner is Runner.INSTALLED:
        total, protected = read_installed_summary(report, tier)
        return JobReport(commit, None, total, None, protected, results)
    if INSTALLED in report:
        raise CheckoutError("report", f"unexpected installed runner in `{tier}`")
    return JobReport(commit, *summaries(report, tier, base), results)


def path_report(lines, summary, tier):
    """Bind the printed scope and notices. Exclude timing and the worker log path."""
    if not lines:
        return None
    error = CheckoutError("report", f"unexpected `{tier}` report")
    header = re.fullmatch(
        r"PASS      protected-diff: ([1-9][0-9]{0,19}) examined in [0-9]+\.[0-9] s, "
        r"([1-9][0-9]{0,19}) findings on rows that do not gate", lines[0]
    )
    if tier != "full" or not header:
        raise error
    count = int(header[2])
    shown = min(count, 10)
    if len(lines) != 1 + shown + (count > shown):
        raise error
    if count > shown and lines[-1] != f"log: {summary[2]}/protected-diff.log":
        raise error
    notices = lines[1:1 + shown]
    for line in notices:
        path, _, detail = line.partition(": protected-diff: ")
        message, _, fix = detail.partition("; ")
        if not path.strip() or ":" in path or not message.strip() or not fix.strip():
            raise error
        if path.startswith(("PASS ", "FAIL ", "UNKNOWN ", "REPORT ", "SKIP ", "DEFER ",
                            "GATE-DIFF ", "##", "[command]")):
            raise error
    evidence = "\n".join([header[1], header[2], *notices])
    return ProtectedDiff(count, shown, sha256(evidence.encode()).hexdigest())


def build_time(report, tier, base):
    """Older logs have no time or no profile. Never infer either value."""
    builds = [i for i, line in enumerate(report) if line.startswith("merge-base build")]
    if not builds:
        return None
    index = builds[0]
    prefix = f"merge-base build: {base} built in "
    if (len(builds) != 1 or index + 1 >= len(report) or report[index + 1] != "merge-base run: " + base
            or not report[index].startswith(prefix)):
        raise CheckoutError("build", f"unexpected `{tier}` merge-base build")
    duration = report[index][len(prefix):]
    if not re.fullmatch(r"(?:0|[1-9][0-9]{0,19})\.[0-9] s(?: \((?:release|harness-ci)\))?", duration):
        raise CheckoutError("build", f"invalid `{tier}` base build time or profile")
    return duration


def step_times(line):
    """Recognize the runner's optional display line without recording its contents."""
    prefix = "Slowest steps (ms) "
    fields = line.removeprefix(prefix).split(" ", 3)
    position = r"#[1-9][0-9]{0,19}"
    if not line.startswith(prefix) or len(fields) > 3:
        return False
    labels = set()
    previous = 2**128 - 1
    for field in fields:
        label, _, value = field.partition("=")
        if label in labels or not re.fullmatch(r"0|[1-9][0-9]{0,38}", value) or int(value) > previous:
            return False
        if not matches_label(label, position):
            return False
        labels.add(label)
        previous = int(value)
    return True


def remove_step_times(report, tier):
    times = [i for i, line in enumerate(report) if line.startswith("Slowest steps")]
    if times:
        if times != [len(report) - 2] or not step_times(report[-2]):
            raise CheckoutError("report", f"unexpected `{tier}` report")
        report = report[:-2] + report[-1:]
    return report


def read_installed_summary(report, tier):
    """An installed runner runs the default core steps in a single pass."""
    error = CheckoutError("report", f"unexpected `{tier}` installed runner report")
    marker = position(report, INSTALLED, tier)
    if marker < 3 or report[marker - 1] != "##[endgroup]":
        raise error
    command = f"harness verify {tier} --ci"
    if report[0] not in (command, f"\x1b[36;1m{command}\x1b[0m"):
        raise error
    if not report[1].startswith("shell: "):
        raise error
    environment = report[2:marker - 1]
    if environment and (environment[0] != "env:" or
                        any(not line.startswith("  ") for line in environment[1:])):
        raise error
    if sum(line.count(" skipped. Logs: ") for line in report) != 1:
        raise error
    body = remove_step_times(report[marker + 1:], tier)
    if not body:
        raise error
    total = SUMMARY.fullmatch(body[-1])
    if not total or not re.fullmatch(
        r"[1-9][0-9]{0,19} passed, 0 failed, 0 unknown, 0 deferred, [0-9]{1,20} skipped", total[1]
    ):
        raise error
    return total[1], path_report(body[:-1], total, tier)


def summaries(report, tier, base):
    """Match the two final summaries to their headers and reject extra results."""
    build = build_time(report, tier, base)
    report = remove_step_times(report, tier)
    markers = ("merge-base run:", "branch run:", "##[group]Run ")
    headers = [line for line in report if line.startswith(markers)]
    if (headers != ["merge-base run: " + base, BRANCH] or len(report) < 4
            or report[-2] != BRANCH or sum(" skipped. Logs: " in line for line in report) != 2):
        raise CheckoutError("report", f"unexpected `{tier}` report")
    first, second = SUMMARY.fullmatch(report[-3]), SUMMARY.fullmatch(report[-1])
    if not first or not second or first[2] == second[2]:
        raise CheckoutError("summary", f"missing or conflicting `{tier}` results")
    details = report[report.index(headers[0]) + 1:-3]
    if details and not first[1].startswith("1 passed,"):
        raise CheckoutError("report", f"unexpected `{tier}` report")
    return first[1], second[1], build, path_report(details, first, tier)
