"""Repeat a stopped local check with shared outputs and in a new project.

Use --isolate to give the retry a separate output file.
Use a debug build of the runner on a POSIX host. This optional probe returns
1 for a false pass, 2 for an invalid trial and 0 for a detected defect in
every retry. Each trial uses its own temporary workspace without Git.
"""

import argparse
import json
import os
import signal
import subprocess
import sys
import tempfile
from contextlib import ExitStack
from enum import Enum
from pathlib import Path

if __package__:
    from .probe_contention import launch, setup, until_signal
else:
    from probe_contention import launch, setup, until_signal

# Hold a copy of the previous input until the new build has written its output.
# The separate shell allows a step timeout to leave a worker behind.
PROGRAM = """set -eu
wait_for() {
    left=$2
    until test -f "$1"; do
        test "$left" -gt 0 && test ! -f .artifacts/stop || return 1
        left=$((left - 1))
        sleep 0.01
    done
}
if test -f .artifacts/hold; then
    (
        cp src/value .artifacts/old
        touch .artifacts/ready
        wait_for .artifacts/built 800
        mv .artifacts/old .artifacts/product
        touch .artifacts/done
    ) &
    wait
    exit
fi
output=.artifacts/product
if test -f .artifacts/isolate; then output=.artifacts/fresh; fi
cp src/value "$output"
if test -f .artifacts/ready && test ! -f .artifacts/done; then
    touch .artifacts/built
    wait_for .artifacts/done 50 || exit 2
fi
value=$(cat "$output")
echo "$(cat src/value) $value"
test "$value" = valid
"""


class InvalidTrial(ValueError):
    """The records cannot establish which product the program used."""


class Route(Enum):
    DIRECT = "direct"
    WORKSPACE = "workspace"


class Cause(Enum):
    STOPPED = "stopped"
    TIMEOUT = "timeout"


class Result(Enum):
    STALE = (0, "PASS", "ok", 1, "broken valid")
    DETECTED = (1, "FAIL", "fail", 1, "broken broken")
    REPAIRED = (0, "PASS", "ok", 1, "valid valid")
    SKIPPED = (0, "SKIP", "skipped", 0, "")


def read_result(path, code, steps=()):
    gate = json.loads(path.read_bytes())
    step = json.loads((path.parent / "quality/quick.json").read_bytes())
    output = path.parent / "quick.stdout"
    text = output.read_text().strip() if output.exists() else ""
    rows = [line for line in gate["lines"] if line.split()[1:2] == ["quick:"]]
    if (
        gate["code"] != code
        or gate["tier"] != "fast"
        or gate["steps"] != list(steps)
        or gate["staged"] is not False
        or step["step"] != "quick"
        or len(rows) != 1
    ):
        raise InvalidTrial("inconsistent gate or step")
    label = rows[0].split()[0]
    if label == "SKIP" and rows[0].partition(": ")[2] != "no changed path matches":
        raise InvalidTrial("unexpected skip reason")
    try:
        return Result((code, label, step["state"], step["examined"], text))
    except ValueError as error:
        raise InvalidTrial("unexpected step evidence") from error


def prepare(base, cause):
    root = setup(base, False)
    (root / "trial.sh").write_text(PROGRAM)
    if cause is Cause.TIMEOUT:
        gates = root / "harness/gates.toml"
        gates.write_text(gates.read_text().replace("timeout_s = 30", "timeout_s = 1"))
    return root


def interrupt(stack, binary, root, cause):
    artifacts = root / ".artifacts"
    artifacts.mkdir(exist_ok=True)
    stack.callback((artifacts / "stop").touch)
    hold = artifacts / "hold"
    hold.touch()
    (root / "src/value").write_text("valid")
    first = launch(stack, binary, root.parent, root, "first")
    ready = artifacts / "ready"
    until_signal(first, ready.exists)
    if not ready.exists() or (artifacts / "old").read_text() != "valid":
        raise InvalidTrial("the worker did not save its input")
    if cause is Cause.STOPPED:
        first.kill()
    code = first.wait(timeout=5)
    records = list(root.glob(".artifacts/verify/*/gate.json"))
    if cause is Cause.TIMEOUT:
        if (
            code != 1
            or len(records) != 1
            or "timeout after 1 s" not in records[0].read_text()
        ):
            raise InvalidTrial("the program did not reach its timeout")
    elif code != -signal.SIGKILL or records:
        raise InvalidTrial("the first verifier completed before interruption")
    hold.unlink()


def verify(binary, root, route, *flags):
    def records():
        return set(root.glob(".artifacts/verify/*/gate.json"))

    before = records()
    command = [binary, "verify", "fast", *flags]
    if route is Route.WORKSPACE:
        command.append("--all-repos")
    base = root.parent
    result = subprocess.run(
        command,
        check=False,
        cwd=base if route is Route.WORKSPACE else root,
        env={
            "PATH": os.defpath,
            "HOME": str(base),
            "HARNESS_AGENT": "1",
            "HARNESS_SESSION": "retry",
            "GIT_CEILING_DIRECTORIES": str(base),
        },
        stdin=subprocess.DEVNULL,
        capture_output=True,
        timeout=12,
    )
    added = records() - before
    if len(added) != 1:
        raise InvalidTrial("expected one new gate")
    steps = ("quick",) if "--step" in flags else ()
    return read_result(added.pop(), result.returncode, steps)


def trial(binary, route, cause, isolate):
    with tempfile.TemporaryDirectory() as work, ExitStack() as stack:
        base = Path(work).resolve()
        original = prepare(base / "original", cause)
        interrupt(stack, binary, original, cause)
        (original / "src/value").write_text("broken")
        if isolate:
            (original / ".artifacts/isolate").touch()
        first = verify(binary, original, route)
        if first not in (Result.STALE, Result.DETECTED):
            raise InvalidTrial("the retry did not examine the changed input")
        retries = [
            verify(binary, original, route, *flags)
            for flags in ([], ["--step", "quick"], ["--all-units"])
        ]
        if Result.REPAIRED in retries:
            raise InvalidTrial("the input changed before repair")
        if not (original / ".artifacts/done").exists():
            raise InvalidTrial("missing evidence of the late write")

        # Recreate the same inputs without the first folder's reports or history.
        fresh = prepare(base / "fresh", cause)
        source = fresh / "src/value"
        source.write_text("broken")
        if verify(binary, fresh, route) is not Result.DETECTED:
            raise InvalidTrial("the independent check missed the fault")
        source.write_text("valid")
        if verify(binary, fresh, route) is not Result.REPAIRED:
            raise InvalidTrial("repair did not pass the independent check")
        stale = Result.STALE in [first, *retries]
        if not stale and any(item is not Result.DETECTED for item in retries):
            raise InvalidTrial("a retry after a failed check missed the defect")
        results = " ".join(item.name for item in [first, *retries])
        print(f"{route.value} {cause.value} {results} fresh DETECTED REPAIRED")
        return stale


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--binary", type=Path, default=Path("runner/target/debug/harness")
    )
    parser.add_argument("--isolate", action="store_true")
    options = parser.parse_args()
    binary = options.binary.resolve()
    if os.name != "posix":
        parser.error("use a POSIX host")
    try:
        findings = [
            trial(binary, route, cause, options.isolate)
            for cause in Cause
            for route in Route
        ]
    except (
        OSError,
        ValueError,
        KeyError,
        TypeError,
        subprocess.SubprocessError,
    ) as error:
        reason = str(error) if isinstance(error, InvalidTrial) else type(error).__name__
        print(
            f"invalid trial `{reason}` (R-166)\nhelp: verify the local build and repeat the trial",
            file=sys.stderr,
        )
        return 2
    if any(findings):
        print(
            f"stale output in `{sum(findings)}` trials (R-166)\nhelp: repeat in a fresh project",
            file=sys.stderr,
        )
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
