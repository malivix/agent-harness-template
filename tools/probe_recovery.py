"""Limit one verifier's file sizes in a temporary project on macOS or Linux.

Run python3 -B tools/probe_recovery.py after building the runner. A finding
returns 1. An invalid experiment returns 2. No limit applies to the shell.
"""

import argparse
import json
import os
from pathlib import Path
import signal
import subprocess
import sys
import tempfile

if __package__:
    from .probe_feedback import fixture, require
else:
    from probe_feedback import fixture, require


def project(root):
    fixture(root)
    gates = root / "harness/gates.toml"
    gates.write_text(gates.read_text().replace('"true"', '"test -f src/required"'))
    (root / "src/broken").unlink()
    return root


def command(binary, root, *args, limit=None, interrupt=False):
    def restrict():
        import resource
        resource.setrlimit(resource.RLIMIT_CORE, (0, 0))
        signal.signal(signal.SIGXFSZ, signal.SIG_DFL if interrupt else signal.SIG_IGN)
        resource.setrlimit(resource.RLIMIT_FSIZE, (limit, limit))

    env = dict(PATH=os.defpath, HOME=str(root.parent), HARNESS_AGENT="1", HARNESS_SESSION="trial",
               GIT_CEILING_DIRECTORIES=str(root.parent), GIT_CONFIG_NOSYSTEM="1")
    return subprocess.run([binary, *args], cwd=root, env=env, stdin=subprocess.DEVNULL,
                          capture_output=True, text=True, timeout=15,
                          preexec_fn=restrict if limit else None)


def verify(binary, root, limit=None, interrupt=False):
    def runs():
        return set(root.glob(".artifacts/verify/*"))

    before = runs()
    result = command(binary, root, "verify", "fast", limit=limit, interrupt=interrupt)
    added = runs() - before
    require(len(added) == 1, "Expected a new run directory")
    folder = added.pop()
    gate = folder / "gate.json"
    if interrupt:
        require(result.returncode == -signal.SIGXFSZ, "The file limit did not stop the verifier")
    elif limit:
        require(result.returncode == 4 and "cannot write" in result.stderr,
                "The experiment did not reach a write failure")
    else:
        saved = json.loads(gate.read_bytes())
        require(saved["code"] == result.returncode, "The recorded status differs from the exit")
    return result, gate


def checked(binary, root, state):
    result, gate = verify(binary, root)
    lines = json.loads(gate.read_bytes())["lines"]
    return (any(row.startswith(f"{state:<10}quick:") for row in lines)
            and result.returncode == int(state == "FAIL"))


def gate_cut(binary, root):
    (root / "src/required").touch()
    require(checked(binary, root, "PASS"), "The gate control failed")
    (root / "src/required").unlink()
    require(checked(binary, root, "FAIL"), "The fault control passed")
    previous = max(root.glob(".artifacts/verify/*/gate.json"))
    (root / "src/required").write_text("repair")
    old = (root / ".harness/state/snapshot.json").read_bytes()
    # The long checkout path appears in the gate log reference only.
    # Allow the snapshot to finish so the write fails inside the gate.
    result, gate = verify(binary, root, limit=len(old) + 10)
    require("gate.json" in result.stderr, "The limit affected another file before the gate")
    report = command(binary, root, "blocked", "synthetic interruption")
    require(report.returncode == 0, "No blocked report")
    body = (root / report.stdout.splitlines()[-1]).read_text()
    kept = old == (root / ".harness/state/snapshot.json").read_bytes()
    prior = previous.parent.name in body and "quick (fail)" in body
    retry = checked(binary, root, "PASS")
    return not gate.exists() and prior and kept and retry


def snapshot_cut(binary, root, interrupt=False):
    required = root / "src/required"
    required.touch()
    require(checked(binary, root, "PASS"), "The snapshot control failed")
    state = root / ".harness/state/snapshot.json"
    old = state.read_bytes()
    for i in range(45):
        (root / f"src/input-{i}").touch()
    limit = 2048
    result, gate = verify(binary, root, limit=limit, interrupt=interrupt)
    if interrupt:
        partials = [state, *state.parent.glob(".snapshot.json.new-*")]
        require(any(path.stat().st_size == limit for path in partials),
                "The signal interrupted a different file")
    else:
        require("snapshot.json" in result.stderr, "The limit affected another file before the snapshot")
    unchanged = state.read_bytes() == old
    runs = (root / ".harness/ledger/run.jsonl").read_text().splitlines()
    for item in (root / "src").iterdir():
        item.unlink()
    detected = checked(binary, root, "FAIL")
    required.write_text("repair")
    retry = checked(binary, root, "PASS") and checked(binary, root, "SKIP")
    print(f"Snapshot kept={unchanged}, gate absent={not gate.exists()}, "
          f"completed runs={len(runs)}, removal detected={detected}")
    return unchanged and not gate.exists() and len(runs) == 1 and detected and retry


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=Path("runner/target/debug/harness"))
    args = parser.parse_args()
    require(sys.platform in ("darwin", "linux"), "Use macOS or Linux")
    binary = args.binary.resolve()
    require(binary.is_file(), "Build the runner first")
    with tempfile.TemporaryDirectory(prefix="recovery-") as temp:
        base = Path(temp).resolve()
        gate = gate_cut(binary, project(base / ("gate-" + "x" * 200)))
        print("CLEAR gate interruption" if gate else "FINDING gate interruption")
        snapshot = snapshot_cut(binary, project(base / "snapshot"))
        print("CLEAR snapshot interruption" if snapshot else "FINDING snapshot interruption")
        killed = snapshot_cut(binary, project(base / "killed"), interrupt=True)
        print("CLEAR verifier stopped during write" if killed else "FINDING verifier stopped during write")
    return int(not (gate and snapshot and killed))


if __name__ == "__main__":
    raise SystemExit(main())
