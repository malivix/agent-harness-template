"""Build the Cargo test targets once, then run up to N test binaries at the same time.

`cargo test` runs its test binaries one after another, so the step takes the sum of the
targets. Most targets wait on child processes and leave processors idle.

Usage: python3 -B cargo_test_targets.py [--jobs N] [-- <cargo test arguments>]
The number of jobs comes from --jobs, else HARNESS_TEST_JOBS, else 2. One job runs plain
`cargo test` with the same arguments. With more, each binary's output is printed whole when
it ends. The run fails if the build, any binary or the doc tests fail; every target still runs.
"""

import json
import os
import subprocess
import sys
import threading
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

DEFAULT_JOBS = 2
KIND_ORDER = {"lib": 0, "test": 1, "bin": 2}


def jobs_from(argv):
    """Return the job count and the Cargo arguments, or exit 2 on a bad count."""
    jobs = os.environ.get("HARNESS_TEST_JOBS", str(DEFAULT_JOBS))
    source = "HARNESS_TEST_JOBS"
    cargo_args = []
    rest = list(argv)
    if "--" in rest:
        split = rest.index("--")
        rest, cargo_args = rest[:split], rest[split + 1:]
    if rest[:1] == ["--jobs"] and len(rest) == 2:
        jobs, source = rest[1], "--jobs"
    elif rest:
        sys.exit(f"usage: cargo_test_targets.py [--jobs N] [-- <cargo test arguments>]; got {rest}")
    if not jobs.isdigit() or int(jobs) < 1:
        print(f"{source} must be a whole number of 1 or more, got {jobs!r}", file=sys.stderr)
        sys.exit(2)
    return int(jobs), cargo_args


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


def run_binary(message, cargo):
    manifest_dir = str(Path(message["manifest_path"]).parent)
    env = dict(os.environ, CARGO=cargo, CARGO_MANIFEST_DIR=manifest_dir)
    header = f"     Running {message['target']['src_path']} ({message['executable']})"
    process = subprocess.run(
        [message["executable"]], cwd=manifest_dir, env=env,
        stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
    )
    return message["target"]["name"], header, process.returncode, process.stdout


def run_doc_tests(cargo, cargo_args):
    process = subprocess.run(
        [cargo, "test", *cargo_args, "--doc"], stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
    )
    return "doc-tests", "   Doc-tests", process.returncode, process.stdout


def outcome(done, name):
    """Count a target that could not start as a failed target."""
    try:
        return done.result()
    except OSError as error:
        return name, f"     Running {name}", 1, f"error: {error}\n".encode()


def main(argv):
    jobs, cargo_args = jobs_from(argv)
    cargo = os.environ.get("CARGO", "cargo")
    if jobs == 1:
        sys.stdout.flush()
        return subprocess.run([cargo, "test", *cargo_args]).returncode
    targets = build(cargo, cargo_args)
    lock = threading.Lock()
    failed = []

    def report(result):
        name, header, code, output = result
        with lock:
            sys.stdout.write(f"{header}\n")
            sys.stdout.flush()
            sys.stdout.buffer.write(output)
            sys.stdout.buffer.flush()
            if code != 0:
                failed.append(name)

    with ThreadPoolExecutor(max_workers=jobs) as pool:
        work = [pool.submit(run_binary, target, cargo) for target in targets]
        work.append(pool.submit(run_doc_tests, cargo, cargo_args))
        for future, name in zip(work, [t["target"]["name"] for t in targets] + ["doc-tests"]):
            future.add_done_callback(lambda done, name=name: report(outcome(done, name)))
    if failed:
        print(f"error: {len(failed)} test target(s) failed: {', '.join(failed)}")
        return 101
    print(f"all {len(targets)} test targets and the doc tests passed with {jobs} job(s)")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
