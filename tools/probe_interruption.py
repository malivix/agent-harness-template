"""Repeat a stopped local check with shared outputs and in a new project.

Use --isolate to give the retry a separate output file.
Use --junit to test a late report from a stopped verifier's worker.
Add --per-run to let the runner assign the report path on each attempt.
Use a debug build of the runner on a POSIX host. This optional probe returns
1 for a false pass, 2 for an invalid trial and 0 for a detected defect in
every retry. Each trial uses its own temporary workspace without Git.
"""

import argparse
import json
import os
import select
import shlex
import signal
import subprocess
import sys
import tempfile
from contextlib import ExitStack
from enum import Enum
from pathlib import Path
from typing import NamedTuple

if __package__:
    from .probe_contention import launch, setup, until_signal
else:
    from probe_contention import launch, setup, until_signal

EVIDENCE_BYTES = 128 * 1024
STOP_SECONDS = 5
VERIFY_SECONDS = 12
WORKER_SECONDS = 10

# Hold a copy of the previous input until the new build has written its output.
# The separate shell allows a step timeout to leave a worker behind.
PROGRAM = """set -eu
worker_limit=800
retry_limit=50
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
        wait_for .artifacts/built "$worker_limit"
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
    wait_for .artifacts/done "$retry_limit" || exit 2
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


class OutputMode(Enum):
    SHARED = "shared"
    ISOLATED = "isolated"
    PER_RUN = "per-run"


class Result(Enum):
    STALE = (0, "PASS", "ok", 1, "broken valid")
    DETECTED = (1, "FAIL", "fail", 1, "broken broken")
    REPAIRED = (0, "PASS", "ok", 1, "valid valid")
    SKIPPED = (0, "SKIP", "skipped", 0, "")


def read_evidence(path):
    with path.open("rb") as stream:
        data = stream.read(EVIDENCE_BYTES + 1)
    if len(data) > EVIDENCE_BYTES:
        raise InvalidTrial("evidence exceeds the file limit")
    return data.decode("utf-8")


def read_record(path):
    def unique_fields(pairs):
        record = dict(pairs)
        if len(record) != len(pairs):
            raise InvalidTrial("repeated record field")
        return record

    record = json.loads(read_evidence(path), object_pairs_hook=unique_fields)
    if not isinstance(record, dict):
        raise InvalidTrial("expected a record")
    return record


def read_gate(path, code, steps):
    gate = read_record(path)
    lines = gate.get("lines")
    if (
        type(gate.get("code")) is not int
        or gate["code"] != code
        or gate.get("tier") != "fast"
        or gate.get("steps") != list(steps)
        or gate.get("staged") is not False
        or not isinstance(lines, list)
        or not all(isinstance(line, str) for line in lines)
    ):
        raise InvalidTrial("inconsistent gate")
    rows = [line for line in lines if line.split()[1:2] == ["quick:"]]
    if len(rows) != 1:
        raise InvalidTrial("expected one test row")
    return rows[0]


def read_result(path, code, steps=()):
    row = read_gate(path, code, steps)
    step = read_record(path.parent / "quality/quick.json")
    output = path.parent / "quick.stdout"
    text = read_evidence(output).strip() if output.exists() else ""
    if step.get("step") != "quick" or type(step.get("examined")) is not int:
        raise InvalidTrial("inconsistent step")
    label = row.split()[0]
    if label == "SKIP" and row.partition(": ")[2] != "no changed path matches":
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


def interrupt(stack, binary, root, cause, ready_pipe=None):
    previous = "valid" if ready_pipe is None else PASS_XML
    artifacts = root / ".artifacts"
    artifacts.mkdir(exist_ok=True)
    stack.callback((artifacts / "stop").touch)
    hold = artifacts / "hold"
    hold.touch()
    (root / "src/value").write_text(previous)
    first = launch(stack, binary, root.parent, root, "first")
    ready = artifacts / "ready"
    if ready_pipe is None:
        until_signal(first, ready.exists)
    elif not select.select([ready_pipe], [], [], VERIFY_SECONDS)[0]:
        raise InvalidTrial(f"JUnit worker readiness exceeded {VERIFY_SECONDS} s")
    elif os.read(ready_pipe, 1) != b"1":
        raise InvalidTrial("unexpected JUnit worker signal")
    if not ready.exists() or read_evidence(artifacts / "old") != previous:
        raise InvalidTrial("the worker did not save its input")
    if cause is Cause.STOPPED:
        first.kill()
    code = first.wait(timeout=STOP_SECONDS)
    records = list(root.glob(".artifacts/verify/*/gate.json"))
    if cause is Cause.TIMEOUT:
        if (
            code != 1
            or len(records) != 1
            or not read_gate(records[0], code, ["quick"]).startswith(
                "FAIL      quick: timeout after 1 s"
            )
        ):
            raise InvalidTrial("the program did not reach its timeout")
    elif code != -signal.SIGKILL or records:
        raise InvalidTrial("the first verifier completed before interruption")
    hold.unlink()


def run_gate(binary, root, route, *flags):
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
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
        timeout=VERIFY_SECONDS,
    )
    added = records() - before
    if len(added) != 1:
        raise InvalidTrial("expected one new gate")
    return added.pop(), result.returncode


def verify(binary, root, route, *flags):
    gate, code = run_gate(binary, root, route, *flags)
    steps = ("quick",) if "--step" in flags else ()
    return read_result(gate, code, steps)


def trial(binary, route, cause, mode):
    with tempfile.TemporaryDirectory() as work, ExitStack() as stack:
        base = Path(work).resolve()
        original = prepare(base / "original", cause)
        interrupt(stack, binary, original, cause)
        (original / "src/value").write_text("broken")
        if mode is OutputMode.ISOLATED:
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
        return Result.STALE if stale else Result.DETECTED


# Each listener opens its pipe before it signals the next writer. A failed
# peer cannot leave a surviving worker blocked on opening or reading a pipe.
JUNIT_WORKER = """import os
import select
import shutil
import sys
from pathlib import Path

limit = WORKER_SECONDS
folder = Path(".artifacts")


def signal(name):
    fd = os.open(folder / name, os.O_WRONLY | os.O_NONBLOCK)
    try:
        os.write(fd, b"1")
    finally:
        os.close(fd)


def exchange(send, receive):
    fd = os.open(folder / receive, os.O_RDWR | os.O_NONBLOCK)
    try:
        signal(send)
        if not select.select([fd], [], [], limit)[0]:
            print(f"timeout {receive}")
            raise TimeoutError(f"waiting for {receive} exceeded {limit} s")
        if os.read(fd, 1) != b"1":
            print(f"unexpected {receive}")
            raise ValueError(f"unexpected signal for {receive}")
    finally:
        os.close(fd)


output = folder / ("fresh" if (folder / "isolate").exists() else "product")
if len(sys.argv) == 2:
    output = Path(sys.argv[1])
if (folder / "hold").exists():
    shutil.copyfile("src/value", folder / "old")
    (folder / "ready").touch()
    exchange("saved", "replace")
    (folder / "old").replace(output)
    (folder / "done").touch()
    signal("replaced")
else:
    shutil.copyfile("src/value", output)
    shutil.copyfile(output, output.parent / "written")
    if not (folder / "done").exists():
        exchange("replace", "replaced")
"""


REPORT = '<testsuite><testcase classname="Order" name="price">{}</testcase></testsuite>'
PASS_XML = REPORT.format("")
FAIL_XML = REPORT.format("<failure/>")


class JunitEvidence(NamedTuple):
    code: int
    row: str
    step: dict
    exporter: str
    written: str
    actual: str


def classify_junit(evidence, expected):
    if evidence.exporter == "timeout replaced\n":
        raise InvalidTrial(f"JUnit report replacement exceeded {WORKER_SECONDS} s")
    if evidence.exporter == "unexpected replaced\n":
        raise InvalidTrial("unexpected JUnit replacement signal")
    if evidence.exporter != "exported\n":
        raise InvalidTrial("missing successful JUnit export")
    step = evidence.step
    if (
        step.get("step") != "quick"
        or type(step.get("examined")) is not int
        or step["examined"] != 1
        or evidence.written != expected
    ):
        raise InvalidTrial("missing test or incorrect report before the late write")
    verdict = (evidence.code, step.get("state"))
    if (
        evidence.actual == PASS_XML
        and verdict == (0, "ok")
        and evidence.row.startswith("PASS      quick: 1 examined ")
        and step.get("findings") == []
    ):
        return Result.REPAIRED if expected == PASS_XML else Result.STALE
    if (
        evidence.actual == expected == FAIL_XML
        and verdict == (1, "fail")
        and evidence.row == "FAIL      quick: 1 failing findings"
    ):
        findings = step.get("findings")
        if (
            isinstance(findings, list)
            and len(findings) == 1
            and isinstance(findings[0], dict)
            and findings[0].get("message") == "test Order price failed"
        ):
            return Result.DETECTED
    raise InvalidTrial("JUnit report disagrees with the gate or test result")


def read_junit(gate, code, report, expected):
    evidence = JunitEvidence(
        code,
        read_gate(gate, code, ("quick",)),
        read_record(gate.parent / "quality/quick.json"),
        read_evidence(gate.parent / "quick.stdout"),
        read_evidence(report.parent / "written"),
        read_evidence(report),
    )
    return classify_junit(evidence, expected)


def check_junit(binary, root, route, report, expected):
    gate, code = run_gate(binary, root, route, "--step", "quick")
    if report is None:
        report = gate.parent / ".junit-quick/report.xml"
    return read_junit(gate, code, report, expected), report


def junit_trial(binary, route, mode):
    with tempfile.TemporaryDirectory() as work, ExitStack() as stack:
        root = setup(Path(work).resolve(), False)
        artifacts = root / ".artifacts"
        name = "fresh" if mode is OutputMode.ISOLATED else "product"
        gates = root / "harness/gates.toml"
        parser = f'parser = "junit"\nreport = ".artifacts/{name}"'
        report = artifacts / name
        config = gates.read_text()
        if mode is OutputMode.PER_RUN:
            report = None
            parser = 'parser = "junit"'
            config = config.replace('["-c", "sh trial.sh"]', '["trial.sh", "{junit}"]')
        gates.write_text(config.replace('parser = "exit-code"', parser, 1))
        # The exporter exits successfully. The report carries the test verdict.
        (root / "trial.py").write_text(
            f"WORKER_SECONDS = {WORKER_SECONDS}\n" + JUNIT_WORKER
        )
        command = f"{shlex.quote(sys.executable)} -I -B trial.py"
        if mode is OutputMode.PER_RUN:
            command += ' "$1"'
        # A failing XML row alone cannot establish that the retry completed.
        (root / "trial.sh").write_text(
            f"if test -f .artifacts/hold; then exec {command}; fi\n"
            f"{command} && echo exported\n"
        )
        artifacts.mkdir()
        for pipe in ("saved", "replace", "replaced"):
            os.mkfifo(artifacts / pipe)
        saved = os.open(artifacts / "saved", os.O_RDWR | os.O_NONBLOCK)
        stack.callback(os.close, saved)
        interrupt(stack, binary, root, Cause.STOPPED, saved)
        if mode is OutputMode.ISOLATED:
            (artifacts / "isolate").touch()
        source = root / "src/value"
        source.write_text(FAIL_XML)
        first = artifacts / "product"
        if mode is OutputMode.PER_RUN:
            (run,) = (artifacts / "verify").iterdir()
            first = run / ".junit-quick/report.xml"
        retry, path = check_junit(binary, root, route, report, FAIL_XML)
        if not (artifacts / "done").exists() or read_evidence(first) != PASS_XML:
            raise InvalidTrial("missing late JUnit report")
        # A repair must produce new evidence even if the late report also passed.
        if mode is not OutputMode.PER_RUN:
            path.rename(artifacts / "retry.xml")
            (artifacts / "written").rename(artifacts / "before-replacement.xml")
        source.write_text(PASS_XML)
        repair, repaired = check_junit(binary, root, route, report, PASS_XML)
        if mode is OutputMode.PER_RUN and (
            len({first, path, repaired}) != 3 or read_evidence(path) != FAIL_XML
        ):
            raise InvalidTrial("the repair reused an earlier report")
        if repair is not Result.REPAIRED:
            raise InvalidTrial("missing repair result")
        print(f"{route.value} junit {retry.name} {repair.name}")
        return retry


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--binary", type=Path, default=Path("runner/target/debug/harness")
    )
    modes = parser.add_mutually_exclusive_group()
    modes.add_argument(
        "--isolate",
        action="store_const",
        const=OutputMode.ISOLATED,
        default=OutputMode.SHARED,
    )
    modes.add_argument(
        "--per-run", dest="isolate", action="store_const", const=OutputMode.PER_RUN
    )
    parser.add_argument("--junit", action="store_true", help="test late JUnit reports")
    options = parser.parse_args()
    if options.isolate is OutputMode.PER_RUN and not options.junit:
        parser.error("--per-run requires --junit")
    if os.name != "posix":
        parser.error("use a POSIX host")
    try:
        binary = options.binary.resolve()
        if options.junit:
            outcomes = [junit_trial(binary, route, options.isolate) for route in Route]
        else:
            outcomes = [
                trial(binary, route, cause, options.isolate)
                for cause in Cause
                for route in Route
            ]
    except (
        OSError,
        ValueError,
        KeyError,
        TypeError,
        RecursionError,
        subprocess.SubprocessError,
    ) as error:
        reason = str(error) if isinstance(error, InvalidTrial) else type(error).__name__
        print(
            f"invalid trial `{reason}` (R-166)\nhelp: verify the local build and repeat the trial",
            file=sys.stderr,
        )
        return 2
    findings = outcomes.count(Result.STALE)
    if findings:
        print(
            f"stale output in `{findings}` trials (R-166)\nhelp: repeat in a fresh project",
            file=sys.stderr,
        )
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
