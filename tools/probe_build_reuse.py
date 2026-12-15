"""Measure the cost of sending one branch binary between CI steps."""

import argparse
import json
import os
import re
import shutil
import sys
import tempfile
from pathlib import Path
from time import monotonic_ns

if __package__:
    from . import probe_suite_timing as trial
    from .ci_tools import chunks, tool_hash
else:
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    import probe_suite_timing as trial
    from ci_tools import chunks, tool_hash


RECORD_LIMIT = 4096
INSTALL_SECONDS = 120
VERSION_SECONDS = 10
JOB_SECONDS = 360


def check_revision(version, revision):
    """Match the full commit on the sole output line."""
    if not re.fullmatch(r"harness \S+ \(build revision " + re.escape(revision) + r"\)", version):
        raise ValueError("unexpected build revision")


def check_copy(binary, digest):
    """Require a nonempty regular file with the exact source digest."""
    if tool_hash(binary) != digest or not (size := binary.stat().st_size):
        raise ValueError("empty or changed binary")
    return size


def compare(fast, full, transfer, full_tail, fast_tail=0):
    """Estimate worker and elapsed savings with concurrent starts and upload overlap."""
    if any(type(n) is not int or n <= 0 for n in (fast, full, transfer)):
        raise ValueError("expected positive measurements")
    if any(type(n) is not int or n < 0 for n in (full_tail, fast_tail)):
        raise ValueError("expected nonnegative work after install")
    finish = fast + fast_tail
    parallel = max(finish, full + full_tail)
    shared = max(finish, fast + transfer + full_tail)
    return full - transfer, parallel - shared


def install(repo, work, tier, revision, cache=None):
    """Time the real offline installer in a fresh job directory."""
    work.mkdir(mode=0o700)
    env = {k: os.environ[k] for k in ("PATH", "HOME", "RUSTUP_HOME", "RUSTUP_TOOLCHAIN",
                                      "CARGO_HOME") if k in os.environ}
    env.update(GITHUB_JOB=tier, RUNNER_TEMP=str(work), CARGO_NET_OFFLINE="true",
               GITHUB_PATH=str(work / "path"), GITHUB_ENV=str(work / "env"),
               GIT_CONFIG_GLOBAL=os.devnull, GIT_CONFIG_NOSYSTEM="1")
    if cache is not None:
        env.update(cache)
    start = monotonic_ns()
    run = trial.run_bounded(
        [sys.executable, "-I", "-B", "runner/ci-branch.py", str(INSTALL_SECONDS)],
        trial.LIMIT_BYTES, INSTALL_SECONDS + VERSION_SECONDS, env, cwd=repo, diagnostic=True,
    )
    elapsed = (monotonic_ns() - start) // 1_000_000
    run.check_returncode()
    binary = work / "branch.build/bin/harness"
    result = trial.run_bounded([binary, "--version"], RECORD_LIMIT, VERSION_SECONDS, env, cwd=repo)
    result.check_returncode()
    check_revision(result.stdout.decode().removesuffix("\n"), revision)
    return binary, elapsed


def build(dest, first):
    """Keep only the local timing record and one binary for the round trip."""
    dest.mkdir(mode=0o700)
    revision = trial.run_git(trial.ROOT, "rev-parse", "HEAD")
    record = {"revision": revision, "first": first}
    order = ("fast", "full") if first == "fast" else ("full", "fast")
    with tempfile.TemporaryDirectory() as work:
        root = Path(work).resolve()
        repo = trial.make_checkout(root, "source", revision).parent
        for tier in order:
            binary, elapsed = install(repo, root / tier, tier, revision)
            record[tier] = elapsed
            record[tier + "_sha256"] = tool_hash(binary)
            if tier == "fast":
                shutil.copyfile(binary, dest / "harness")
                check_copy(dest / "harness", record["fast_sha256"])
    record.update(run=os.environ.get("GITHUB_RUN_ID"), attempt=os.environ.get("GITHUB_RUN_ATTEMPT"),
                  start_ns=monotonic_ns())
    (dest / "record.json").write_text(json.dumps(record))
    print(json.dumps(record, sort_keys=True))


def transfer_ms(record, env, end_ns):
    """Match the attempt before measuring the interval on this worker."""
    for key in ("run", "attempt"):
        value = record[key]
        if not isinstance(value, str) or not re.fullmatch(r"[1-9][0-9]*", value):
            raise ValueError("missing or invalid workflow identity")
        if value != env.get("GITHUB_RUN_ID" if key == "run" else "GITHUB_RUN_ATTEMPT"):
            raise ValueError("different workflow attempt")
    start = record["start_ns"]
    if type(start) is not int or not 0 < start < end_ns <= start + JOB_SECONDS * 1_000_000_000:
        raise ValueError("invalid round trip duration")
    return (end_ns - start) // 1_000_000


def report(args):
    """Compare local evidence with a returned file. Never run the downloaded copy."""
    data = b"".join(chunks(args.source / "record.json", RECORD_LIMIT))
    record = json.loads(data)
    if record["revision"] != trial.run_git(trial.ROOT, "rev-parse", "HEAD"):
        raise ValueError("source revision changed")
    size = check_copy(args.returned, record["fast_sha256"])
    elapsed = transfer_ms(record, os.environ, monotonic_ns())
    worker, wall = compare(record["fast"], record["full"], elapsed,
                           args.full_tail_ms, args.fast_tail_ms)
    print(json.dumps(dict(record, bytes=size, transfer_ms=elapsed,
                          fast_tail_ms=args.fast_tail_ms, full_tail_ms=args.full_tail_ms,
                          model_worker_saved_ms=worker, model_elapsed_saved_ms=wall),
                     sort_keys=True))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    setup = commands.add_parser("build")
    setup.add_argument("dest", type=Path)
    setup.add_argument("--first", required=True, choices=["fast", "full"])
    read = commands.add_parser("report")
    read.add_argument("source", type=Path)
    read.add_argument("returned", type=Path)
    read.add_argument("--fast-tail-ms", type=int, default=0)
    read.add_argument("--full-tail-ms", type=int, default=0)
    args = parser.parse_args()
    if args.command == "build":
        build(args.dest, args.first)
    else:
        report(args)


if __name__ == "__main__":
    main()
