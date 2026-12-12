"""Measure memory during a no-Git snapshot on macOS or Linux.

Run python3 -B tools/probe_snapshot.py after building the runner. Compare the
result with --binary <earlier build>. The probe reports 1 if peak memory grows
by at least the input size and 2 for an invalid trial. It adds no gate.
"""

import argparse
from hashlib import sha256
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


MIB = 1024 * 1024
BLOCK = bytes(range(256)) * 256
SIZES = (0, 1, 55, 56, 63, 64, 65, 119, 120, 127, 128, 129, 65535, 65536, 65537)


def digest(path):
    value = sha256()
    with path.open("rb") as stream:
        while data := stream.read(len(BLOCK)):
            value.update(data)
    return value.hexdigest()


def run(binary, root, expect):
    env = dict(PATH=os.defpath, HOME=str(root.parent), HARNESS_AGENT="1", HARNESS_SESSION="probe",
               GIT_CEILING_DIRECTORIES=str(root.parent), GIT_CONFIG_NOSYSTEM="1")
    before = set(root.glob(".artifacts/verify/*/gate.json"))
    result = subprocess.run([binary, "verify", "fast"], cwd=root, env=env,
                            stdin=subprocess.DEVNULL, capture_output=True, timeout=30)
    added = set(root.glob(".artifacts/verify/*/gate.json")) - before
    require(result.returncode == expect and len(added) == 1, "Unexpected exit or missing gate")
    gate = json.loads(added.pop().read_text())
    row = "FAIL      quick:" if expect else "PASS      quick:"
    require(gate["code"] == expect and any(line.startswith(row) for line in gate["lines"]),
            "Wrong result for the input check")


def measure(binary, size):
    import resource
    with tempfile.TemporaryDirectory(prefix="snapshot-") as temp:
        root = fixture(Path(temp).resolve() / "project")
        gates = root / "harness/gates.toml"
        gates.write_text(gates.read_text().replace('"true"', '"test ! -f .artifacts/fault"'))
        for count in SIZES:
            (root / f"src/case-{count}").write_bytes((BLOCK * 2)[:count])
        sample = root / "src/sample"
        with sample.open("wb") as stream:
            for _ in range(size * MIB // len(BLOCK)):
                stream.write(BLOCK)
        started = monotonic()
        run(binary, root, 0)
        elapsed = monotonic() - started
        peak = resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss
        peak_bytes = peak if sys.platform == "darwin" else peak * 1024
        require(peak_bytes > 0, "Missing memory measurement")
        snapshot = root / ".harness/state/snapshot.json"
        saved = snapshot.read_bytes()
        files = json.loads(saved)["files"]
        for path in (root / "src").iterdir():
            require(files.get("src/" + path.name) == digest(path), "Digest mismatch")
        if size:
            (root / ".artifacts/fault").touch()
            with sample.open("r+b") as stream:
                stream.seek(-1, os.SEEK_END)
                stream.write(b"!")
            run(binary, root, 1)
            require(snapshot.read_bytes() == saved, "A failed gate replaced the snapshot")
        print(f"Input {size} MiB, peak {peak_bytes / MIB:.2f} MiB, first run {elapsed:.2f} s")
        return peak_bytes


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=Path("runner/target/debug/harness"))
    args = parser.parse_args()
    require(sys.platform in ("darwin", "linux"), "Run this probe on Linux or macOS")
    binary = args.binary.resolve()
    # RUSAGE_CHILDREN measures the largest child so far. Run the control first.
    control = measure(binary, 0)
    large = measure(binary, 32)
    finding = large - control >= 32 * MIB
    print("FINDING" if finding else "CLEAR", f"Peak change {(large - control) / MIB:.2f} MiB.")
    return int(finding)


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError) as error:
        print(f"ERROR  Invalid experiment ({type(error).__name__}).", file=sys.stderr)
        sys.exit(2)
