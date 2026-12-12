#!/usr/bin/env python3
"""Probe four feedback risks in temporary folders. Use Python 3 and a local runner.

Build the runner with cargo build --locked --offline in runner.
From the project root, run python3 tools/probe_feedback.py.
Exit 0 means no finding, 1 means a finding and 2 means an invalid experiment.
This optional experiment uses synthetic data. It does not change any gate.
"""

import argparse
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile
from time import monotonic


def require(condition, reason):
    if not condition:
        print(f"ERROR  {reason}", file=sys.stderr)
        sys.exit(2)


def fixture(root):
    for folder in ("harness", "src"):
        (root / folder).mkdir(parents=True)
    (root / "AGENTS.md").write_text(
        "# Probe\n\nSynthetic project.\n\n## Safety\n\nUse local data.\n\n"
        "## Commands\n\nRun the test.\n\n## Where things live\n\nSee src.\n\n"
        "## How to work\n\nTest first.\n\n## Done means\n\nThe test passes.\n"
    )
    (root / "CLAUDE.md").write_text("@AGENTS.md\n")
    (root / "src/broken").write_text("one defect\n")
    (root / "harness/project.toml").write_text('[workspace]\nlayout = "folder"\nvcs = "none"\n')
    gates = 'version = 1\n[repo]\ndefault_branch = "main"\n'
    quality = "version = 1\n"
    for tier, step, command, stage in (
        ("fast", "quick", "true", "gate"),
        ("full", "slow-test", "test ! -f src/broken", "gate"),
        ("scheduled", "signal", "echo warning", "report"),
    ):
        gates += (
            f'[[{tier}]]\nid = "{step}"\nprogram = "sh"\nargs = ["-c", "{command}"]\n'
            'measure = "QM-38"\ntimeout_s = 5\nwhen_changed = ["src/**"]\n'
        )
        if step == "signal":
            gates += 'parser = "lines"\npattern = "^(?P<msg>warning)$"\n'
        else:
            gates += 'parser = "exit-code"\n'
        quality += (
            f'[[row]]\nqm = "QM-38"\nstep = "{step}"\ntier = "{tier}"\n'
            f'mode = "{stage}"\nstage = "{stage}"\nthreshold = "0"\ndirection = "down"\ntool = "sh"\n'
        )
    (root / "harness/gates.toml").write_text(gates)
    (root / "harness/quality.toml").write_text(quality)
    return root


def run(root, *args, session="probe", codes=(0,)):
    env = dict(PATH=os.defpath, HOME=str(root.parent), HARNESS_AGENT="1", HARNESS_SESSION=session)
    result = subprocess.run(
        [runner, *args], cwd=root, env=env, stdin=subprocess.DEVNULL,
        capture_output=True, text=True, timeout=10,
    )
    require(result.returncode in codes, f"{args[0]} exited with {result.returncode}")
    return result


def verify(root, tier, step, *flags):
    def records():
        return set(root.glob(".artifacts/verify/*/gate.json"))

    before = records()
    result = run(root, "verify", tier, *flags, codes=(0, 1))
    added = records() - before
    require(len(added) == 1, "Expected one new gate record")
    path = added.pop()
    gate = json.loads(path.read_text())
    require(gate["tier"] == tier and gate["code"] == result.returncode, "Wrong gate record")
    data = json.loads((path.parent / "quality" / (step + ".json")).read_text())
    require(data["step"] == step, "Wrong step record")
    if data["state"] == "skipped":
        require(result.returncode == 0 and any(
            f"{step}: no changed path matches" in line for line in gate["lines"]
        ), "Unexpected skip")
        return "skipped"
    expected = "fail" if step == "slow-test" else "ok"
    require(data["state"] == expected and result.returncode == int(expected == "fail"),
            "Unexpected step result")
    messages = [item["message"] for item in data["findings"]]
    expected_messages = {
        "quick": [],
        "slow-test": ["the program exited with 1 and printed nothing"],
        "signal": ["warning"],
    }
    require(messages == expected_messages[step], "Unexpected finding")
    return data["state"]


def check_ledger(root, count):
    require(f"; {count} records checked" in run(root, "ledger", "verify").stdout,
            "The ledger does not contain the expected records")


def proposals(root, count):
    check_ledger(root, count)
    require(f"improve: {count} records read," in run(root, "improve").stdout,
            "The proposal command did not read the expected records")
    return {path.name[11:] for path in root.glob("docs/harness/proposals/*.md")}


def questions(root, kind):
    for i in range(10):
        run(root, "ledger", "add", "--class", kind, "--check", "probe",
            "--summary", "synthetic", session=f"probe{i}")
    check_ledger(root, 10 if kind == "run" else 20)
    text = run(root, "stats").stdout
    rate = re.search(r"^questions per session: (not enough data|[0-9.]+) ", text, re.M)
    require(rate, "Missing question rate")
    return rate.group(1)


def probe(base):
    control = fixture(base / "control")
    require(verify(control, "full", "slow-test") == "fail", "Full missed the control")
    require(not proposals(control, 2), "Unexpected proposal before the retry")
    require(verify(control, "full", "slow-test") == "fail", "Retry missed the control")
    retry = proposals(control, 4)
    require(retry <= {"rule-test-fail-qm-38.md"}, "Unexpected type of retry proposal")
    yield bool(retry), f"One failure gave 0 rule proposals. One retry gave {len(retry)}."

    filtered = fixture(base / "filtered")
    require(verify(filtered, "fast", "quick", "--step", "quick") == "ok",
            "The focused fast check did not run")
    require(verify(filtered, "full", "slow-test") == "fail",
            "The focused check consumed the change")

    subject = fixture(base / "ordered")
    require(verify(subject, "fast", "quick") == "ok", "Fast missed the control")
    outcome = verify(subject, "full", "slow-test")
    yield outcome == "skipped", f"The full check failed first. After fast, its state was {outcome}."

    reports = fixture(base / "reports")
    for _ in range(10):
        require(verify(reports, "scheduled", "signal", "--step", "signal") == "ok",
                "The signal check did not run")
    first = proposals(reports, 10)
    second = proposals(reports, 10)
    require(second <= {"retire-run-signal.md", "planted-test-run-signal.md"} and first <= second,
            "Unexpected proposal for the signal check")
    retired = "retire-run-signal.md" in second
    yield retired, f"Ten warnings. Two runs of improve. Retirement proposals = {int(retired)}."

    notes = fixture(base / "notes")
    before = questions(notes, "run")
    after = questions(notes, "question")
    require(before in ("0.00", "not enough data"), "Unexpected question count in the control")
    yield after not in ("0.00", "not enough data"), (
        f"Questions per session before and after the synthetic question notes = {before}, {after}."
    )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=Path("runner/target/debug/harness"))
    args = parser.parse_args()
    start = monotonic()
    try:
        runner = args.binary.resolve()
        require(runner.is_file() and os.access(runner, os.X_OK), "Build the runner first")
        with tempfile.TemporaryDirectory(prefix="feedback-") as temp:
            results = list(probe(Path(temp)))
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError) as error:
        print(f"ERROR  Invalid experiment ({type(error).__name__}).", file=sys.stderr)
        sys.exit(2)
    for finding, message in results:
        print("FINDING" if finding else "CLEAR", message)
    print(f"Elapsed {monotonic() - start:.2f} s")
    sys.exit(int(any(finding for finding, _ in results)))
