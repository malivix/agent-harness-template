"""Time complete runner test schedules on one disposable Linux or macOS worker."""

import hashlib
import json
import os
import platform
import re
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from time import monotonic

if __package__:
    from . import probe_suite_timing as trial
else:
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    import probe_suite_timing as trial


HEADER = re.compile(r" +Running (?:unittests )?(\S+) \(.+\)| +Doc-tests (\S+)")
SECONDS = r"[0-9]+(?:\.[0-9]+)?s"
FOOTER = re.compile(
    rf"all doctests ran in {SECONDS}; merged doctests compilation took {SECONDS}"
)
RUN_LIMIT_SECONDS = 240


def parse_suite(rows, listing):
    """Match every row and the totals, including empty binary targets."""
    if len(rows) < (1 if listing else 2):
        raise ValueError("incomplete suite")
    cases = {}
    pattern = r"(.+): test" if listing else r"test (.+) \.\.\. (ok|ignored(?:, .+)?)"
    for row in rows[0 if listing else 1 : -1]:
        case = re.fullmatch(pattern, row)
        if not case or case[1] in cases:
            raise ValueError("invalid or duplicate test")
        cases[case[1]] = None if listing else case[2]
    count = len(cases)
    total = f"{count} test" + ("" if count == 1 else "s")
    if listing:
        if rows[-1] != f"{total}, 0 benchmarks":
            raise ValueError("invalid test inventory")
    else:
        ignored = sum(state != "ok" for state in cases.values())
        summary = (
            rf"test result: ok\. {count - ignored} passed; 0 failed; {ignored} ignored; "
            rf"0 measured; 0 filtered out; finished in {SECONDS}"
        )
        if rows[0] != f"running {total}" or not re.fullmatch(summary, rows[-1]):
            raise ValueError("invalid test run")
    return cases


def read_runs(results, *, listing=False):
    suites = {}
    for result in results:
        sections = {}
        for row in trial.read_lines(result):
            header = HEADER.fullmatch(row)
            if header:
                key = header[1] or "doc:" + header[2]
                if key in suites or key in sections:
                    raise ValueError("duplicate suite")
                sections[key] = []
            elif sections:
                sections[key].append(row)
            elif not row.lstrip().startswith(("Compiling ", "Finished ", "Blocking ")):
                raise ValueError("unknown Cargo output")
        if not sections:
            raise ValueError("no suite output")
        for key, rows in sections.items():
            if key.startswith("doc:") and rows and FOOTER.fullmatch(rows[-1]):
                rows.pop()
            suites[key] = parse_suite(rows, listing)
    if not suites:
        raise ValueError("empty schedule")
    return suites


def check_lists(reference, listed, ignored):
    for result, only_ignored in ((listed, False), (ignored, True)):
        expected = read_runs([result], listing=True)
        names = {
            suite: {
                name
                for name, state in cases.items()
                if not only_ignored or state != "ok"
            }
            for suite, cases in reference.items()
        }
        if names != {suite: set(cases) for suite, cases in expected.items()}:
            raise ValueError("run differs from Cargo test list")


def cargo(folder, *args):
    target = str(folder / "target")
    env = dict(
        trial.make_environment(),
        CARGO_NET_OFFLINE="true",
        CARGO_INCREMENTAL="0",
        CARGO_TARGET_DIR=target,
        CARGO_BUILD_TARGET_DIR=target,
        CARGO_BUILD_BUILD_DIR=target,
    )
    for name in (
        "RUSTC_WRAPPER",
        "RUSTC_WORKSPACE_WRAPPER",
        "RUSTFLAGS",
        "CARGO_ENCODED_RUSTFLAGS",
    ):
        env.pop(name, None)
    # Keep Cargo's suite headings and libtest's results in the same bounded pipe.
    command = [
        "/bin/sh",
        "-c",
        'exec cargo test --offline --locked --color never "$@" 2>&1',
        "cargo",
        *args,
    ]
    return trial.run_bounded(
        command, trial.LIMIT_BYTES, RUN_LIMIT_SECONDS, env, cwd=folder
    )


def child_seconds():
    times = os.times()
    return times.children_user + times.children_system


def split_overlap(library, integration, docs):
    """Require the main commands to overlap. Count any overlap with doctests too."""
    shared = trial.require_overlap_seconds([library, integration])
    return shared + max(0, min(library[1], docs[1]) - max(library[0], docs[0]))


def measure(mode, folders):
    mode = trial.Schedule(mode)

    def run(folder, *args):
        start = monotonic()
        result = cargo(folder, *args)
        end = monotonic()
        result.check_returncode()
        return result, (start, end)

    cpu = child_seconds()
    start = monotonic()
    overlap = 0
    if mode is trial.Schedule.SERIAL:
        (single,) = folders
        samples = [run(single)]
    else:
        library, rest = folders
        with ThreadPoolExecutor(max_workers=1) as pool:
            lib = pool.submit(run, library, "--lib")
            integration = run(rest, "--bins", "--test", "*")
            docs = run(rest, "--doc")
            samples = [lib.result(), integration, docs]
        overlap = split_overlap(*(interval for _, interval in samples))
    times = {
        "seconds": round(monotonic() - start, 3),
        "child_cpu_seconds": round(child_seconds() - cpu, 3),
        "overlap_seconds": round(overlap, 3),
        "command_seconds": [round(end - begin, 3) for _, (begin, end) in samples],
    }
    return read_runs([result for result, _ in samples]), times


def compare(parent, revision):
    report = {}
    folders = {}
    for name, copies in (("serial", ["single"]), ("split", ["library", "rest"])):
        start = monotonic()
        folders[name] = [trial.make_checkout(parent, copy, revision) for copy in copies]
        report[name + "_checkout_seconds"] = round(monotonic() - start, 3)

    reference = None
    for phase, name in (
        ("cold", "serial"),
        ("cold", "split"),
        ("warm", "split"),
        ("warm", "serial"),
    ):
        label = f"{phase}_{name}"
        print(f"running {label}", file=sys.stderr, flush=True)
        cases, report[label] = measure(name, folders[name])
        if reference is None:
            reference = cases
        elif cases != reference:
            raise ValueError(f"{label} changed the test inventory or results")

    single = folders["serial"][0]
    check_lists(
        reference,
        cargo(single, "--", "--list"),
        cargo(single, "--", "--ignored", "--list"),
    )
    states = [state for suite in reference.values() for state in suite.values()]
    if "ok" not in states:
        raise ValueError("no passing tests")
    report.update(
        suites=len(reference),
        passed=states.count("ok"),
        ignored=len(states) - states.count("ok"),
        sha256=hashlib.sha256(
            json.dumps(reference, sort_keys=True).encode()
        ).hexdigest(),
    )
    return report


def main():
    revision = trial.run_git(trial.ROOT, "rev-parse", "HEAD")
    with tempfile.TemporaryDirectory(prefix="runner-schedules-") as work:
        report = compare(Path(work), revision)
    print(
        json.dumps(
            dict(revision=revision, machine=platform.machine(), **report),
            sort_keys=True,
        )
    )


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        sys.exit(
            f"runner trial failed: {trial.describe_failure(error)}\nhelp: rerun the affected Cargo command separately"
        )
