"""Build the Cargo test targets once, then run test binaries four at a time, the doc tests included.

`cargo test` runs its test binaries one after another, so the step takes the sum of the
targets. Most targets wait on child processes and leave processors idle.

Usage: python3 -B cargo_test_targets.py [--jobs N] [--deadline-s S] [-- <cargo test args>]
The job count comes from --jobs, else HARNESS_TEST_JOBS, else 4. Through `harness verify` the
runner clears the environment, so the gate runs 4 locally, and `ci_env` sets
HARNESS_TEST_JOBS=1 in CI; a shell variable has no effect there. One job runs plain
`cargo test --no-fail-fast` with the same arguments. Arguments after a second `--` go to each test binary.

With more jobs, each target prints a start line, and its output is printed whole when it
ends. The run fails if the build, any binary or the doc tests fail; every target still runs.
The --deadline-s limit counts from the start of the script, build included. So `harness verify`
builds in a step before this one; then the build here has nothing to do. On the limit, or on
SIGTERM or SIGINT, the script kills the process group of each running target, prints their
partial output, says how long the build took, names the unfinished ones and exits 124, 143 or 130. Each target runs in its
own process group, so nested cargo and rustc processes stop with it. A local timeout kills
only the script, so set the deadline below the step timeout. A supervised run sends TERM to
the script's group before KILL; the script handles TERM, but a KILL alone would leave the
targets' own groups running.
"""

import json
import os
import signal
import subprocess
import sys
import tempfile
import time
from pathlib import Path

DEFAULT_JOBS = 4
KIND_ORDER = {"lib": 0, "test": 1, "bin": 2}
USAGE = "usage: cargo_test_targets.py [--jobs N] [--deadline-s S] [-- <cargo test arguments>]"
STOP_CODES = {"SIGTERM": 143, "SIGINT": 130}
SIGNALS = {signal.SIGTERM, signal.SIGINT}


class Stop(Exception):
    """A signal or the deadline ends the run."""


def whole_number(value, source):
    if not value.isdigit() or int(value) < 1:
        print(f"{source} must be a whole number of 1 or more, got {value!r}", file=sys.stderr)
        sys.exit(2)
    return int(value)


def options(argv):
    """Return the job count, the deadline, the Cargo options and the test binary arguments."""
    rest, cargo_args = list(argv), []
    if "--" in rest:
        split = rest.index("--")
        rest, cargo_args = rest[:split], rest[split + 1:]
    jobs = whole_number(os.environ.get("HARNESS_TEST_JOBS", str(DEFAULT_JOBS)), "HARNESS_TEST_JOBS")
    deadline = None
    while rest:
        if rest[0] == "--jobs" and len(rest) > 1:
            jobs = whole_number(rest[1], "--jobs")
        elif rest[0] == "--deadline-s" and len(rest) > 1:
            deadline = whole_number(rest[1], "--deadline-s")
        else:
            sys.exit(f"{USAGE}; got {rest}")
        rest = rest[2:]
    test_args = []
    if "--" in cargo_args:
        split = cargo_args.index("--")
        cargo_args, test_args = cargo_args[:split], cargo_args[split + 1:]
    return jobs, deadline, cargo_args, test_args


def start(command, cwd=None, env=None, stdout=None):
    """Start a command in its own process group, so a stop reaches its own children."""
    log = tempfile.TemporaryFile()
    process = subprocess.Popen(
        command, cwd=cwd, env=env, stdout=stdout or log, stderr=None if stdout else log,
        process_group=0,
    )
    return process, log


def build(cargo, cargo_args, limit):
    """Build every test target once and return them in run order."""
    command = [cargo, "test", *cargo_args, "--no-run", "--message-format=json-render-diagnostics"]
    output = tempfile.TemporaryFile()
    process, log = start(command, stdout=output)
    try:
        while process.poll() is None:
            check(limit)
            time.sleep(0.05)
    except Stop as reason:
        note = "no test ran; the next run goes on with the build"
        stop(reason, [("build", "   Building", process, log)], [], note)
    if process.returncode != 0:
        sys.exit(process.returncode)
    targets = []
    for line in read_back(output).decode().splitlines():
        message = json.loads(line) if line.startswith("{") else {}
        if (
            message.get("reason") == "compiler-artifact"
            and message.get("profile", {}).get("test")
            and message.get("executable")
        ):
            kind = message["target"]["kind"][0]
            targets.append((KIND_ORDER.get(kind, 3), message["target"]["name"], message))
    if not targets:
        sys.exit("cargo built no test target")
    return [message for _, _, message in sorted(targets, key=lambda item: item[:2])]


def plans(targets, cargo, cargo_args, test_args):
    """Yield (name, header, command, cwd, env) for each binary, then the doc tests."""
    for message in targets:
        name = message["target"].get("name", "?")
        manifest_dir = str(Path(message["manifest_path"]).parent)
        env = dict(os.environ, CARGO=cargo, CARGO_MANIFEST_DIR=manifest_dir)
        header = f"     Running {message['target'].get('src_path', name)} ({message['executable']})"
        yield name, header, [message["executable"], *test_args], manifest_dir, env
    doc = [cargo, "test", *cargo_args, "--doc", *(["--", *test_args] if test_args else [])]
    yield "doc-tests", "   Doc-tests", doc, None, None


def describe(code):
    """The words of Cargo for a signal, so that `harness` finds its number."""
    if code >= 0:
        return f"exit {code}"
    return f"signal: {-code}, {signal.Signals(-code).name}"


def emit(text, output=b""):
    sys.stdout.write(f"{text}\n")
    sys.stdout.flush()
    sys.stdout.buffer.write(output)
    sys.stdout.buffer.flush()


def read_back(log):
    log.flush()
    log.seek(0)
    return log.read()


received = []


def on_signal(number, _frame):
    """Only record the signal: the loops check it once each child is registered."""
    received.append(signal.Signals(number).name)


def check(limit):
    """Raise Stop on a received signal or once `limit`, (end time, seconds), has passed."""
    if received:
        raise Stop(received[0])
    if limit is not None and time.monotonic() > limit[0]:
        raise Stop(f"deadline of {limit[1]} s")


def stop(reason, running, waiting, note):
    """Kill each running group, print its partial output, name the unfinished, and exit."""
    for number in SIGNALS:
        signal.signal(number, signal.SIG_IGN)
    for name, header, process, log in running:
        if process.poll() is None and process.pid > 1:
            try:
                os.killpg(process.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
        process.wait()
        emit(f"{header} (stopped)", read_back(log))
    emit(f"note: {note}")
    unfinished = [name for name, *_ in running] + [plan[0] for plan in waiting]
    emit(f"error: stopped by {reason}; unfinished: {', '.join(unfinished) or 'none'}")
    sys.exit(STOP_CODES.get(str(reason), 124))


def run_all(work, jobs, limit, built_s):
    """Run the plans, `jobs` at a time, in the main thread. Return the failed names."""
    waiting, running, failed = list(work), [], []
    try:
        while waiting or running:
            while waiting and len(running) < jobs:
                name, header, command, cwd, env = waiting.pop(0)
                emit(f"    Starting {name}")
                try:
                    process, log = start(command, cwd=cwd, env=env)
                except OSError as error:
                    emit(header, f"error: {error}\n".encode())
                    failed.append(f"{name} (could not start)")
                    continue
                running.append((name, header, process, log))
            for item in list(running):
                name, header, process, log = item
                code = process.poll()
                if code is None:
                    continue
                running.remove(item)
                emit(header, read_back(log))
                if code != 0:
                    failed.append(f"{name} ({describe(code)})")
            check(limit)
            time.sleep(0.05)
    except Stop as reason:
        note = f"the build took {built_s:.0f} s of the time; a rerun does not repeat it"
        stop(reason, running, waiting, note)
    return failed


def main(argv):
    jobs, deadline, cargo_args, test_args = options(argv)
    cargo = os.environ.get("CARGO", "cargo")
    if jobs == 1:
        sys.stdout.flush()
        rest = ["--", *test_args] if test_args else []
        return subprocess.run([cargo, "test", "--no-fail-fast", *cargo_args, *rest]).returncode
    # The deadline counts from here, so it covers the build.
    limit = None if deadline is None else (time.monotonic() + deadline, deadline)
    for number in SIGNALS:
        signal.signal(number, on_signal)
    begin = time.monotonic()
    targets = build(cargo, cargo_args, limit)
    built_s = time.monotonic() - begin
    failed = run_all(list(plans(targets, cargo, cargo_args, test_args)), jobs, limit, built_s)
    if failed:
        emit(f"error: {len(failed)} test target(s) failed: {', '.join(failed)}")
        return 101
    emit(f"all {len(targets)} test targets and the doc tests passed with {jobs} job(s)")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
