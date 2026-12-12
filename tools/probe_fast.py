#!/usr/bin/env python3
"""Compare Git process counts for one and eight fast steps in a folder without Git.

Run python3 -B tools/probe_fast.py from the project root after building the runner.
Use --binary to select another build. The last trial must detect a planted failure.
Exit 0 means no increase, 1 means more Git starts and 2 means an invalid experiment.
Elapsed times are observations only. This optional probe changes no gate.
"""

import argparse
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
from time import monotonic

if __package__:
    from .probe_feedback import fixture, require
else:
    from probe_feedback import fixture, require


STEPS = [f"sample{i}" for i in range(1, 9)]


def project(root):
    fixture(root)
    gates = 'version = 1\n[repo]\ndefault_branch = "main"\n'
    quality = "version = 1\n"
    for step in STEPS:
        gates += (
            f'[[fast]]\nid = "{step}"\nprogram = "sh"\n'
            f'args = ["-c", "echo {step} && test ! -f src/{step}"]\n'
            'measure = "QM-38"\nparser = "exit-code"\ntimeout_s = 5\n'
        )
        quality += (
            f'[[row]]\nqm = "QM-38"\nstep = "{step}"\ntier = "fast"\n'
            'mode = "gate"\nstage = "gate"\nthreshold = "0"\ndirection = "down"\ntool = "sh"\n'
        )
    (root / "harness/gates.toml").write_text(gates)
    (root / "harness/quality.toml").write_text(quality)


def trial(binary, steps, fault=None):
    with tempfile.TemporaryDirectory(prefix="fast-") as temp:
        base = Path(temp).resolve()
        root = base / "project"
        project(root)
        if fault:
            (root / "src" / fault).touch()
        trace = base / "git.jsonl"
        env = dict(PATH=os.defpath, HOME=str(base), HARNESS_AGENT="1", HARNESS_SESSION="probe",
                   GIT_CEILING_DIRECTORIES=str(base), GIT_CONFIG_NOSYSTEM="1",
                   GIT_TRACE2_EVENT=str(trace))
        flags = [word for step in steps for word in ("--step", step)]
        start = monotonic()
        result = subprocess.run([binary, "verify", "fast", *flags], cwd=root, env=env,
                                stdin=subprocess.DEVNULL, capture_output=True, timeout=25)
        elapsed = monotonic() - start
        require(result.returncode == int(bool(fault)), f"Unexpected exit {result.returncode}")
        records = list(root.glob(".artifacts/verify/*/gate.json"))
        require(len(records) == 1, "Expected one gate record")
        gate = json.loads(records[0].read_text())
        require(gate["tier"] == "fast" and gate["steps"] == steps
                and gate["code"] == result.returncode, "Wrong gate record")
        rows = [line.split()[:2] for line in gate["lines"] if line.startswith(("PASS ", "FAIL "))]
        expected_rows = [["FAIL" if step == fault else "PASS", step + ":"] for step in steps]
        require(rows == expected_rows, "Wrong gate rows")
        folder = records[0].parent
        files = sorted((folder / "quality").glob("*.json"))
        require([p.stem for p in files] == steps, "Wrong set of step records")
        for path in files:
            step = path.stem
            data = json.loads(path.read_text())
            expected = "fail" if step == fault else "ok"
            require(data["step"] == step and data["state"] == expected
                    and data["examined"] == 1, f"Wrong result for {step}")
            require((folder / f"{step}.stdout").read_text().splitlines() == [step],
                    f"Missing program output for {step}")
        require(trace.is_file(), "Git did not write a trace")
        calls = sum(json.loads(line)["event"] == "start" for line in trace.read_text().splitlines())
        require(calls, "No Git starts in the trace")
        print(f"Programs {len(steps)}, failures {int(bool(fault))}, Git starts {calls}, {elapsed:.3f} s")
        return calls


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=Path("runner/target/debug/harness"))
    binary = parser.parse_args().binary.resolve()
    require(binary.is_file() and os.access(binary, os.X_OK), "Build the runner first")
    one = trial(binary, STEPS[:1])
    eight = trial(binary, STEPS)
    trial(binary, STEPS, STEPS[-1])
    print("FINDING" if eight > one else "CLEAR", f"Change in Git starts = {eight - one}.")
    return int(eight > one)


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError) as error:
        print(f"ERROR  Invalid experiment ({type(error).__name__}).", file=sys.stderr)
        sys.exit(2)
