"""Build the Cargo test targets once, then run test binaries two at a time, the doc tests included.

`cargo test` runs its test binaries one after another, so the step takes the sum of the
targets. Most targets wait on child processes and leave processors idle.

Usage: python3 -B cargo_test_targets.py [--jobs N] [--deadline-s S] [-- <cargo test args>]
The job count comes from --jobs, else HARNESS_TEST_JOBS, else 2. Through `harness verify` the
runner clears the environment, so the gate runs 2 locally, and `ci_env` sets
HARNESS_TEST_JOBS=1 in CI; a shell variable has no effect there. One job runs plain
`cargo test` with the same arguments. Arguments after a second `--` go to each test binary.

With more jobs, each target prints a start line, and its output is printed whole when it
ends. The run fails if the build, any binary or the doc tests fail; every target still runs.
On SIGTERM, SIGINT or the --deadline-s limit, the script stops the running targets, prints
their partial output and exits non-zero. Children stay in the script's process group, so a
group signal from the runner reaches them too.
"""

import json
import os
import signal
import subprocess
import sys
import tempfile
import time
from pathlib import Path

DEFAULT_JOBS = 2
KIND_ORDER = {"lib": 0, "test": 1, "bin": 2}
USAGE = "usage: cargo_test_targets.py [--jobs N] [--deadline-s S] [-- <cargo test arguments>]"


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


def build(cargo, cargo_args):
    """Build every test target once and return them in run order."""
    command = [cargo, "test", *cargo_args, "--no-run", "--message-format=json-render-diagnostics"]
    process = subprocess.run(command, stdout=subprocess.PIPE, text=True)
    if process.returncode != 0:
        sys.exit(process.returncode)
    targets = []
    for line in process.stdout.splitlines():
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
        if "RUSTUP_TOOLCHAIN" in os.environ:
            env["RUSTUP_TOOLCHAIN"] = os.environ["RUSTUP_TOOLCHAIN"]
        header = f"     Running {message['target'].get('src_path', name)} ({message['executable']})"
        yield name, header, [message["executable"], *test_args], manifest_dir, env
    doc = [cargo, "test", *cargo_args, "--doc", *(["--", *test_args] if test_args else [])]
    yield "doc-tests", "   Doc-tests", doc, None, None


def describe(code):
    return f"signal {-code}" if code < 0 else f"exit {code}"


def emit(text, output=b""):
    sys.stdout.write(f"{text}\n")
    sys.stdout.flush()
    sys.stdout.buffer.write(output)
    sys.stdout.buffer.flush()


def read_back(log):
    log.flush()
    log.seek(0)
    return log.read()


def run_all(work, jobs, deadline):
    """Run the plans, `jobs` at a time, in the main thread. Return the failed names."""
    end = None if deadline is None else time.monotonic() + deadline
    waiting, running, failed = list(work), [], []
    try:
        while waiting or running:
            while waiting and len(running) < jobs:
                name, header, command, cwd, env = waiting.pop(0)
                emit(f"    Starting {name}")
                log = tempfile.TemporaryFile()
                try:
                    process = subprocess.Popen(command, cwd=cwd, env=env, stdout=log, stderr=log)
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
            if end is not None and time.monotonic() > end:
                raise Stop(f"deadline of {deadline} s")
            time.sleep(0.05)
    except Stop as reason:
        for name, header, process, log in running:
            process.kill()
            process.wait()
            emit(f"{header} (stopped)", read_back(log))
        unfinished = [name for name, *_ in running] + [plan[0] for plan in waiting]
        emit(f"error: stopped by {reason}; unfinished: {', '.join(unfinished) or 'none'}")
        sys.exit(124 if str(reason).startswith("deadline") else 130)
    return failed


def on_signal(number, _frame):
    raise Stop(signal.Signals(number).name)


def main(argv):
    jobs, deadline, cargo_args, test_args = options(argv)
    cargo = os.environ.get("CARGO", "cargo")
    if jobs == 1:
        sys.stdout.flush()
        rest = ["--", *test_args] if test_args else []
        return subprocess.run([cargo, "test", *cargo_args, *rest]).returncode
    signal.signal(signal.SIGTERM, on_signal)
    signal.signal(signal.SIGINT, on_signal)
    targets = build(cargo, cargo_args)
    failed = run_all(list(plans(targets, cargo, cargo_args, test_args)), jobs, deadline)
    if failed:
        emit(f"error: {len(failed)} test target(s) failed: {', '.join(failed)}")
        return 101
    emit(f"all {len(targets)} test targets and the doc tests passed with {jobs} job(s)")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
