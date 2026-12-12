"""Run two local verification commands against one disposable checkout.

Run python3 -B tools/probe_contention.py after building the runner. Exit 0 means
all trials passed, 1 means overlap or lost results and 2 means invalid evidence.
This optional probe uses the shell and a local binary. It needs no network.
"""

import argparse
from contextlib import ExitStack
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
from time import monotonic, sleep

if __package__:
    from .probe_feedback import fixture, require
else:
    from probe_feedback import fixture, require


PROGRAM = """set -eu
if mkdir .artifacts/first 2>/dev/null; then
    cp next.toml harness/project.toml
    touch .artifacts/ready
    while test ! -f .artifacts/release; do sleep 0.02; done
    echo first
    exit 7
fi
echo second
if test ! -f .artifacts/release; then
    touch .artifacts/overlap
    exit 8
fi
"""


def setup(base, move):
    root = fixture(base / "child")
    (base / "harness").mkdir()
    (base / "harness/workspace.toml").write_text('version = 1\n[[repo]]\npath = "child"\n')
    gates = root / "harness/gates.toml"
    gates.write_text(gates.read_text().replace('"true"', '"sh trial.sh"').replace(
        "timeout_s = 5", "timeout_s = 30"))
    (root / "trial.sh").write_text(PROGRAM)
    current = (root / "harness/project.toml").read_text()
    change = '[paths]\nscratch = ".harness/next"\n' if move else ""
    (root / "next.toml").write_text(current + change)
    return root


def launch(stack, binary, base, cwd, name, extra=()):
    env = dict(PATH=os.defpath, HOME=str(base), HARNESS_AGENT="1", HARNESS_SESSION=name,
               GIT_CEILING_DIRECTORIES=str(base), GIT_CONFIG_NOSYSTEM="1")
    err = stack.enter_context((base / name).open("wb"))
    process = subprocess.Popen(
        [binary, "verify", "fast", "--step", "quick", *extra], cwd=cwd, env=env,
        stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=err,
    )
    stack.callback(stop, process)
    return process


def stop(process):
    if process.poll() is None:
        process.kill()
        process.wait(timeout=5)


def until_signal(process, signal):
    deadline = monotonic() + 15
    while not signal() and process.poll() is None:
        if monotonic() >= deadline:
            raise TimeoutError("no response")
        sleep(0.01)


def evidence(root):
    records = list(root.glob(".artifacts/verify/*/gate.json"))
    require(len(records) == 2, "Expected two completed gates")
    actual = []
    for path in records:
        gate = json.loads(path.read_text())
        step = json.loads((path.parent / "quality/quick.json").read_text())
        marker = (path.parent / "quick.stdout").read_text().strip()
        require(step["step"] == "quick" and step["examined"] == 1, "Missing program result")
        actual.append((marker, gate["code"], step["state"]))
    return sorted(actual) == [("first", 1, "fail"), ("second", 0, "ok")]


def trial(binary, move, workspace):
    with tempfile.TemporaryDirectory(prefix="verify-") as temp, ExitStack() as stack:
        base = Path(temp).resolve()
        root = setup(base, move)
        artifacts = root / ".artifacts"
        first = launch(stack, binary, base, root, "holder")
        try:
            until_signal(first, (artifacts / "ready").exists)
            require((artifacts / "ready").exists(), "First program did not start")
            second = launch(stack, binary, base, base if workspace else root, "waiter",
                            ["--all-repos"] if workspace else [])

            def waiting():
                return b"waiting" in (base / "waiter").read_bytes()

            until_signal(second, waiting)
            require(first.poll() is None, "First command exited early")
        finally:
            (artifacts / "release").touch()
        codes = first.wait(timeout=15), second.wait(timeout=15)
        overlap = (artifacts / "overlap").exists()
        valid = evidence(root)
        passed = codes == (1, 0) and waiting() and valid and not overlap
        route = "workspace" if workspace else "direct"
        path = "changed" if move else "unchanged"
        print("CLEAR" if passed else "FINDING", route, path,
              f"overlap={overlap}, exits={codes}, evidence={valid}")
        return passed


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=Path("runner/target/debug/harness"))
    args = parser.parse_args()
    binary = args.binary.resolve()
    start = monotonic()
    results = [trial(binary, move, workspace)
               for workspace in (False, True) for move in (False, True)]
    print(f"Elapsed {monotonic() - start:.2f} s")
    return int(not all(results))


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError) as error:
        print(f"ERROR  Invalid experiment ({type(error).__name__}).", file=sys.stderr)
        sys.exit(2)
