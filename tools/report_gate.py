"""Summarize one saved Git gate. Never infer the latest run or CI coverage."""

import argparse
import json
import os
import re
import stat
import sys
from collections import Counter
from pathlib import Path

LIMIT_BYTES = 8 * 1024 * 1024
FIELDS = {"tier", "head", "code", "clean", "steps", "staged", "lines"}
LABELS = ("PASS", "REPORT", "FAIL", "UNKNOWN", "DEFER", "SKIP", "GATE-DIFF")
HEADER = re.compile(r"([A-Z-]+ +)([a-zA-Z0-9_.-]+(?:@[a-zA-Z0-9_.-]+)?): (.+)", re.DOTALL)
EXAMINED = r"[1-9][0-9]* examined in [0-9]+\.[0-9] s"
SKIP_REASONS = {
    "no changed path matches", "no merge base", "no crate changed",
    "no changed crate has a library target", "no unit selected", "another step covers it",
    "no harness/policy.toml, so harness sync is not set up",
}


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


def valid_sha(sha):
    return isinstance(sha, str) and re.fullmatch(r"[0-9a-f]{40}(?:[0-9a-f]{24})?", sha)


def require(condition, problem):
    if not condition:
        raise RecordError("gate", problem, "check the original command, commit and `gate.json`")


def open_record(path, flags):
    return os.open(path, flags | os.O_NONBLOCK | os.O_NOFOLLOW)


def read_record(folder):
    require(re.fullmatch(r"[0-9]{8}T[0-9]{6}\.[0-9]{3}Z(?:-(?:[2-9]|[1-9][0-9]|100))?", folder.name),
            "expected the run folder from the command")
    require(hasattr(os, "O_NOFOLLOW") and hasattr(os, "O_NONBLOCK"), "requires POSIX file flags")
    require(not folder.is_symlink(), "the run folder is a link")
    with open(folder / "gate.json", "rb", opener=open_record) as stream:
        require(stat.S_ISREG(os.fstat(stream.fileno()).st_mode), "expected a regular file")
        data = stream.read(LIMIT_BYTES + 1)
    require(len(data) <= LIMIT_BYTES, "`gate.json` exceeds `8 MiB`")
    return decode_record(data.decode("utf-8"))


def validate_scope(gate, tier, head):
    require("advisory" not in gate, "advisory record")
    require(gate.keys() == FIELDS, "unexpected gate fields")
    require(valid_sha(head) and head == gate["head"], "expected the full commit ID")
    require(tier == gate["tier"], "wrong tier")
    require(gate["clean"] is True, "the run lacks a stable clean commit")
    require(gate["staged"] is False and gate["steps"] == [], "staged or selected steps")
    require(type(gate["code"]) is int and gate["code"] in (0, 1), "invalid gate exit code")
    lines = gate["lines"]
    require(isinstance(lines, list) and len(lines) >= 2
            and all(isinstance(line, str) for line in lines), "missing gate rows")
    return lines, gate["code"]


def describe(label, reason, index):
    """Return safe detail and whether the reader must inspect the result."""
    if label == "REPORT":
        original = re.fullmatch(r"was ([A-Z-]+): (.+)", reason, re.DOTALL)
        if original:
            prior, detail = original.groups()
            require(prior in LABELS and prior != "REPORT" and detail.strip(), "bad original status")
            summary, is_uncertain = describe(prior, detail, index)
            return f"was {prior} {summary}".rstrip(), is_uncertain or prior != "PASS"
    summary, marker, gaps = reason.partition(", partial lists: ")
    if marker and label in ("PASS", "REPORT"):
        require(gaps.isascii() and gaps.isprintable() and " not compared, " in gaps,
                "invalid list comparison note")
        count, _ = describe(label, summary, index)
        require(re.fullmatch(r"[1-9][0-9]* findings", count),
                "expected findings with a partial list")
        return f"{count}, inspect gate.json lines[{index}] privately", True
    if label == "REPORT":
        match = re.fullmatch(r"([0-9]+ findings), " + EXAMINED, reason)
        require(match, "invalid report count")
        return match[1], False
    if label == "PASS":
        match = re.fullmatch(EXAMINED + r"(?:, ([0-9]+ findings) on rows that do not gate)?", reason)
        require(match, "invalid pass count")
        return match[1] or "", False
    if label == "SKIP" and reason in SKIP_REASONS:
        return reason, False
    if label == "DEFER" and reason == "runs with --ci":
        return reason, False
    if label == "UNKNOWN" and reason == "examined nothing":
        return reason, True
    if label == "FAIL" and re.fullmatch(
        r"ended by a signal|[0-9]+ failing findings|exited with -?[0-9]+|timeout after [0-9]+ s", reason
    ):
        return reason, True
    return f"inspect gate.json lines[{index}] privately", True


def summarize(lines, code, run):
    counts = Counter()
    seen = set()
    details = []
    is_review_needed = False
    is_failure = False
    for index, line in enumerate(lines[:-1]):
        match = HEADER.fullmatch(line)
        if not match:
            require(is_failure, "unrecognized gate row")
            continue
        prefix, step, reason = match.groups()
        label = prefix.rstrip()
        require(label in LABELS and prefix == f"{label:9} " and reason.strip(), "bad row")
        key = (step, label == "GATE-DIFF")
        require(key not in seen, "duplicate step")
        seen.add(key)
        counts[label] += 1
        is_failure = label in ("FAIL", "UNKNOWN")
        summary, is_uncertain = describe(label, reason, index)
        is_review_needed |= is_uncertain
        if summary:
            details.append(f"{label} {step} {summary}")
    printed = (
        f"{counts['PASS'] + counts['REPORT']} passed, {counts['FAIL']} failed, "
        f"{counts['UNKNOWN']} unknown, {counts['DEFER']} deferred, {counts['SKIP']} skipped"
    )
    total, _, path = lines[-1].partition(". Logs: ")
    require(total == printed and path.endswith("/.artifacts/verify/" + run), "wrong totals or run")
    require(code == int(bool(counts["FAIL"] or counts["UNKNOWN"])), "exit code differs from rows")
    split = "  ".join(f"{label} {counts[label]}" for label in LABELS)
    return [printed, split, *details], int(is_review_needed or not counts["PASS"])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("tier", choices=("fast", "full", "scheduled"))
    parser.add_argument("head", help="full expected Git commit ID")
    parser.add_argument("folder", type=Path, help="run folder printed by verify")
    arguments = parser.parse_args()
    try:
        lines, code = validate_scope(read_record(arguments.folder), arguments.tier, arguments.head)
        report, status = summarize(lines, code, arguments.folder.name)
    except RecordError as error:
        print(error, file=sys.stderr)
        return 2
    except (OSError, UnicodeError):
        print("cannot read the gate (gate-input)\nhelp: use a regular UTF-8 file on POSIX", file=sys.stderr)
        return 2
    print(f"{arguments.tier} {arguments.head} {arguments.folder.name} exit {code}")
    print(*report, sep="\n")
    return status


if __name__ == "__main__":
    sys.exit(main())
