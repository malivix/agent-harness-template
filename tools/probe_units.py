"""Measure selection in a disposable monorepo. No tool installation or network.

Run python3 -B tools/probe_units.py after building the runner. Increase --units
or --files for a larger trial. Compare results with --binary <earlier build>.
Exit 1 indicates a wrong selection or result. Exit 2 indicates an invalid trial.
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


PROJECT = """[workspace]
layout = "monorepo"
vcs = "none"

[[unit]]
name = "app"
path = "apps/*"

[scope]
build_inputs = ["shared.txt"]
"""

GATES = """version = 1
[repo]
default_branch = "main"

[[fast]]
id = "quick"
program = "sh"
args = ["trial.sh", "{packages}"]
scope = "changed-units"
parser = "exit-code"
measure = "QM-38"
timeout_s = 5
"""


def setup(root, names, count):
    fixture(root)
    (root / "harness/project.toml").write_text(PROJECT)
    (root / "harness/gates.toml").write_text(GATES)
    quality = root / "harness/quality.toml"
    header, row, _ = quality.read_text().split("[[row]]", 2)
    require('step = "quick"' in row, "Expected the quick measure in the fixture")
    quality.write_text(header + "[[row]]" + row)
    (root / "shared.txt").write_text("v1")
    (root / "trial.sh").write_text('set -eu\necho "$1"\ntest -d "$1"\ntest ! -f "$1/broken"\n')
    for name in names:
        folder = root / "apps" / name
        folder.mkdir(parents=True)
        for i in range(count):
            (folder / f"part{i}.py").write_text(f"value = {i}\n")


def trial(binary, root, label, wanted, failing=None):
    before = set(root.glob(".artifacts/verify/*/gate.json"))
    env = dict(PATH=os.defpath, HOME=str(root.parent), HARNESS_AGENT="1", HARNESS_SESSION="units",
               GIT_CEILING_DIRECTORIES=str(root.parent), GIT_CONFIG_NOSYSTEM="1")
    start = monotonic()
    run = subprocess.run([binary, "verify", "fast"], cwd=root, env=env, stdin=subprocess.DEVNULL,
                         text=True, capture_output=True, timeout=60)
    elapsed = monotonic() - start
    added = set(root.glob(".artifacts/verify/*/gate.json")) - before
    require(len(added) == 1, f"{label} did not produce one gate")
    path = added.pop()
    gate = json.loads(path.read_text())
    output = sorted(path.parent.glob("quick*.stdout"))
    expected = {f"quick@{unit}": f"apps/{unit}" for unit in wanted}
    actual = {file.stem: file.read_text().strip() for file in output}
    valid = run.returncode == gate["code"] == int(failing is not None) and actual == expected
    expected_states = {step: "fail" if step == f"quick@{failing}" else "ok" for step in expected}
    labels = {"FAIL": "fail", "PASS": "ok"}
    rows = [line.split()[:2] for line in gate["lines"] if line.startswith(("FAIL ", "PASS "))]
    observed = [(step.removesuffix(":"), labels[label]) for label, step in rows
                if step.startswith("quick@")]
    valid &= sorted(observed) == sorted(expected_states.items())
    for step, state in expected_states.items():
        data = path.parent / "quality" / (step + ".json")
        if not data.exists():
            valid = False
            break
        record = json.loads(data.read_text())
        valid &= record["step"] == step and record["examined"] == 1 and record["state"] == state
    if failing:
        failures = json.loads((path.parent / "failures.json").read_text())
        valid &= [(row["step"], row["state"]) for row in failures] == [(f"quick@{failing}", "fail")]
    if not wanted:
        valid &= any(line.startswith("SKIP      quick:") for line in gate["lines"])
    print("CLEAR" if valid else "FINDING", label, f"executed={len(actual)}/{len(wanted)}",
          f"exit={run.returncode}", f"{elapsed:.2f} s", flush=True)
    return valid


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=Path("runner/target/debug/harness"))
    parser.add_argument("--units", type=int, default=32)
    parser.add_argument("--files", type=int, default=8, help="files per unit")
    args = parser.parse_args()
    require(args.units >= 2 and args.files > 0, "Use at least two units and one file per unit")
    binary = args.binary.resolve()
    names = [f"unit{i:04}" for i in range(args.units)]
    with tempfile.TemporaryDirectory(prefix="units-") as temp:
        root = Path(temp).resolve() / "project"
        setup(root, names, args.files)
        valid = trial(binary, root, "initial", names)
        valid &= trial(binary, root, "unchanged", [])
        snapshot = root / ".harness/state/snapshot.json"
        saved = snapshot.read_bytes()
        last = names[-1]
        (root / "apps" / last / "broken").touch()
        valid &= trial(binary, root, "single fault", [last], last)
        require(saved == snapshot.read_bytes(), "A failed run advanced the snapshot")
        (root / "shared.txt").write_text("v2")
        valid &= trial(binary, root, "shared input and fault", names, last)
        require(saved == snapshot.read_bytes(), "A failed run advanced the snapshot")
        return int(not valid)


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError) as error:
        print(f"ERROR  Invalid experiment ({type(error).__name__}).", file=sys.stderr)
        sys.exit(2)
