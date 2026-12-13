"""Check whether a root package hides shared inputs from a member.

Run python3 -B tools/probe_cargo_scope.py with a local runner and Cargo.
Use --previous OLD to replay each missed fault from a version 3 snapshot.
After each repair, repeat the edit with the new runner.
Exit 0 means both faults were detected, 1 means a missed fault and 2 means
invalid evidence. This optional trial uses a temporary folder without Git.
"""

import argparse
import hashlib
import json
import os
import re
import stat
import subprocess
import sys
import tempfile
from collections import Counter
from dataclasses import dataclass
from enum import Enum
from pathlib import Path
from time import monotonic

if __package__:
    from .probe_feedback import fixture
else:
    from probe_feedback import fixture

MANIFEST = """[workspace]
members = ["crates/consumer"]
resolver = "2"
[workspace.lints.rust]
unused_variables = "allow"
[package]
name = "shell"
version = "0.1.0"
edition = "2021"
[lints]
workspace = true
"""

GATE = """version = 1
[repo]
default_branch = "main"

[[fast]]
id = "quick"
program = "cargo"
args = ["test", "--offline", "--locked", "--lib", "--no-fail-fast", "{packages}"]
scope = "changed-crates"
parser = "exit-code"
measure = "QM-38"
timeout_s = 30
"""


def setup(root, env):
    fixture(root)
    (root / "src/broken").unlink()
    (root / "harness/project.toml").write_text(
        '[workspace]\nlayout = "folder"\nvcs = "none"\n'
        '[scope]\nbuild_inputs = ["Cargo.toml", "shared.txt"]\n'
    )
    (root / "harness/gates.toml").write_text(GATE)
    quality = root / "harness/quality.toml"
    header, row, _ = quality.read_text().split("[[row]]", 2)
    quality.write_text(
        header + "[[row]]" + row.replace('tool = "sh"', 'tool = "cargo"')
    )
    (root / "Cargo.toml").write_text(MANIFEST)
    (root / "src/lib.rs").write_text(
        '#[test]\nfn check_shell() { assert_eq!(env!("CARGO_PKG_NAME"), "shell"); }\n'
    )
    (root / "shared.txt").write_text("ok")
    member = root / "crates/consumer"
    (member / "src").mkdir(parents=True)
    (member / "Cargo.toml").write_text(
        '[package]\nname = "consumer"\nversion = "0.1.0"\nedition = "2021"\n'
        "[lints]\nworkspace = true\n"
    )
    (member / "src/lib.rs").write_text(
        """#[test]
fn check_consumer() {
    let trial_unused = 1;
    assert_eq!(include_str!("../../../shared.txt"), "ok", "shared data changed");
}
"""
    )
    subprocess.run(
        ["cargo", "generate-lockfile", "--offline"],
        cwd=root,
        env=env,
        check=True,
        timeout=30,
    )


ROOT_PASS = ("check_shell", "ok")
MEMBER_PASS = ("check_consumer", "ok")
MEMBER_FAIL = ("check_consumer", "FAILED")


def results(log):
    tests = []
    summaries = []
    for line in log.splitlines():
        if line.startswith("test result:"):
            summaries.append(line.partition("; finished in ")[0])
        elif line.startswith("test "):
            name, sep, outcome = line[5:].partition(" ... ")
            if not sep or outcome not in ("ok", "FAILED"):
                raise ValueError("unexpected test output")
            tests.append((name, outcome))
    expected = [
        f"test result: {outcome}. {int(outcome == 'ok')} passed; {int(outcome == 'FAILED')} failed; 0 ignored; 0 measured; 0 filtered out"
        for _, outcome in tests
    ]
    if summaries != expected:
        raise ValueError("test results disagree with the Cargo summaries")
    return sorted(tests)


def check_pass(log, expected):
    if results(log) != expected or "error:" in log:
        raise ValueError(f"Expected only these test results: {expected}")


def detected(code, log, kind):
    if code == 0:
        check_pass(log, [ROOT_PASS])
        return False
    if code == 1:
        lines = log.splitlines()
        errors = [line for line in lines if line.startswith("error")]
        if (
            kind == "lint"
            and not results(log)
            and errors
            == [
                "error: unused variable: `trial_unused`",
                "error: could not compile `consumer` (lib test) due to 1 previous error",
            ]
            and any(
                line.strip().startswith("--> crates/consumer/src/lib.rs:")
                for line in lines
            )
        ):
            return True
        if (
            kind == "data"
            and results(log) == [MEMBER_FAIL, ROOT_PASS]
            and "assertion `left == right` failed: shared data changed" in lines
            and errors
            == [
                "error: test failed, to rerun pass `-p consumer --lib`",
                "error: 1 target failed:",
            ]
        ):
            return True
    raise ValueError(f"Expected the planted {kind} failure")


def check_control(code, log):
    if code != 0:
        raise ValueError("Expected both tests to pass")
    check_pass(log, [MEMBER_PASS, ROOT_PASS])


class Mode(Enum):
    DEFAULT = "default"
    WIDE = "all units"
    UPGRADE = "upgrade"
    RETRY = "retry"
    IDLE = "unchanged"


class Step(Enum):
    PASS = "ok"
    FAIL = "fail"
    SKIP = "skipped"


class Verdict(Enum):
    DETECTED = 0
    MISSED = 1


def check_findings(step, findings, lines):
    diagnostics = [line for line in lines if line.lstrip().startswith("quick:")]
    if step is not Step.FAIL and findings == [] and not diagnostics:
        return
    if step is Step.FAIL and isinstance(findings, list) and len(findings) == 1:
        item = findings[0]
        if (
            item["qm"] == "QM-38"
            and isinstance(item["message"], str)
            and item["message"].startswith("the program exited with 101: error")
            and diagnostics == [f"quick: {item['message']}; {item['fix']}"]
        ):
            return
    raise ValueError("the findings disagree with the Cargo exit")


def check_totals(gate, rows, folder, step):
    counts = Counter(row[0] for row in rows)
    totals = (
        f"{counts['PASS'] + counts['REPORT']} passed, {counts['FAIL']} failed, "
        f"{counts['UNKNOWN']} unknown, {counts['DEFER']} deferred, {counts['SKIP']} skipped. Logs: {folder}"
    )
    if gate.get("advisory") != "advisory: no VCS, policy not pinned":
        raise ValueError("expected the advisory for this project without Git")
    totals += f"; {gate['advisory']}"
    lines = gate["lines"]
    if lines[-1] != totals or any(
        re.match(r"^\d+ passed,", line) for line in lines[:-1]
    ):
        raise ValueError("the totals or run folder disagree with the gate rows")
    logs = [line for line in lines if line.startswith("log: ")]
    expected = [f"log: {folder / 'quick.log'}"] if step is Step.FAIL else []
    if logs != expected:
        raise ValueError("the gate refers to the wrong log")


def check_gate(code, gate, record, folder, mode=Mode.DEFAULT):
    lines = gate["lines"]
    if not isinstance(lines, list) or not all(isinstance(line, str) for line in lines):
        raise ValueError("Expected a list of gate lines")
    step = Step(record["state"])
    if (
        type(gate["code"]) is not int
        or gate["code"] != code
        or code != (1 if step is Step.FAIL else 0)
        or gate["tier"] != "fast"
        or gate["steps"] != []
        or gate["staged"] is not False
        or gate["head"] is not None
        or gate["clean"] is not False
        or record["step"] != "quick"
        or type(record["examined"]) is not int
        or record["examined"] != (0 if step is Step.SKIP else 1)
    ):
        raise ValueError("expected a complete fast check without Git")
    if mode is Mode.IDLE and step is not Step.SKIP:
        raise ValueError("the candidate could not reuse its own snapshot")
    if step is Step.SKIP and mode not in (Mode.UPGRADE, Mode.RETRY, Mode.IDLE):
        raise ValueError("unexpected skip outside replay")
    summaries = {
        Step.PASS: r"PASS quick: 1 examined in [0-9]+[.][0-9] s",
        Step.FAIL: "FAIL quick: 1 failing findings",
        Step.SKIP: "SKIP quick: no unit selected",
    }
    labels = {"PASS", "FAIL", "UNKNOWN", "SKIP", "DEFER", "REPORT", "GATE-DIFF"}
    rows = [parts for parts in map(str.split, lines) if parts and parts[0] in labels]
    quick = [" ".join(row) for row in rows if row[1:2] == ["quick:"]]
    if (
        len(quick) != 1
        or not re.fullmatch(summaries[step], quick[0])
        or any(row[0] in ("FAIL", "UNKNOWN") and row[1:2] != ["quick:"] for row in rows)
    ):
        raise ValueError("the gate and step results do not agree")
    check_findings(step, record["findings"], lines)
    check_totals(gate, rows, folder, step)
    return step


def unique_fields(pairs):
    fields = dict(pairs)
    if len(fields) != len(pairs):
        raise ValueError("duplicate field in verification evidence")
    return fields


# Bound individual inputs in this two-package fixture. No project gate uses this limit.
MAX_BYTES = 1024 * 1024
MAX_ENTRIES = 128


def read_file(path):
    meta = path.lstat()
    if (
        not stat.S_ISREG(meta.st_mode)
        or meta.st_nlink != 1
        or path.resolve(strict=True) != path.absolute()
    ):
        raise ValueError(f"expected a regular trial file at `{path}`")
    with path.open("rb") as stream:
        raw = stream.read(MAX_BYTES + 1)
    if len(raw) > MAX_BYTES:
        raise ValueError(f"trial file exceeds one MiB at `{path}`")
    return raw


def read_result(folder, code, mode):
    gate = json.loads(
        read_file(folder / "gate.json").decode(), object_pairs_hook=unique_fields
    )
    record = json.loads(
        read_file(folder / "quality/quick.json").decode(),
        object_pairs_hook=unique_fields,
    )
    step = check_gate(code, gate, record, folder, mode)
    if step is Step.SKIP:
        if any(
            os.path.lexists(folder / name)
            for name in ("quick.log", "quick.stdout", "quick.stderr")
        ):
            raise ValueError("a skipped step has program output")
        return None
    stdout = read_file(folder / "quick.stdout")
    stderr = read_file(folder / "quick.stderr")
    log = read_file(folder / "quick.log")
    if log != stdout + (b"--- stderr ---\n" + stderr if stderr else b""):
        raise ValueError("the log differs from the program output")
    if step is Step.FAIL:
        error = next(
            (
                line.strip()
                for line in stderr.decode().splitlines()
                if line.strip().lower().startswith("error")
            ),
            None,
        )
        if (
            not error
            or record["findings"][0]["message"]
            != f"the program exited with 101: {error}"
        ):
            raise ValueError("the finding differs from the first Cargo error")
    return log.decode()


@dataclass(frozen=True)
class Runner:
    binary: Path
    root: Path
    env: dict

    def verify(self, mode):
        flags = ["--all-units"] if mode is Mode.WIDE else []
        archive = self.root / ".artifacts/verify"
        before = set(entries(archive)) if archive.exists() else set()
        inputs = project_files(self.root)
        start = monotonic()
        run = subprocess.run(
            [self.binary, "verify", "fast", *flags],
            check=False,
            cwd=self.root,
            env=self.env,
            stdin=subprocess.DEVNULL,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
            timeout=45,
        )
        elapsed = monotonic() - start
        if project_files(self.root) != inputs:
            raise ValueError("verification changed the trial inputs")
        (folder,) = set(entries(archive)) - before
        log = read_result(folder, run.returncode, mode)
        return run.returncode, log, elapsed


@dataclass(frozen=True)
class Snapshot:
    raw: bytes
    device: int
    inode: int
    modified_ns: int
    changed_ns: int


def entries(folder):
    with os.scandir(folder) as listing:
        for index, entry in enumerate(listing):
            if index >= MAX_ENTRIES:
                raise ValueError("too many entries for this trial")
            yield Path(entry.path)


def project_files(root):
    files = {}
    pending = [root]
    budget = MAX_ENTRIES
    while pending:
        for file in entries(pending.pop()):
            budget -= 1
            if budget < 0:
                raise ValueError("too many project inputs for this trial")
            if file.is_symlink():
                raise ValueError("unexpected symlink in the trial inputs")
            if file.parent == root and file.name in (
                ".harness",
                ".artifacts",
                "target",
            ):
                continue
            if file.is_dir():
                pending.append(file)
            else:
                files[file.relative_to(root).as_posix()] = hashlib.sha256(
                    read_file(file)
                ).hexdigest()
    return files


def snapshot(root, *, version=None, unchanged=None):
    """Check the complete fast snapshot against the small project on disk."""
    path = root / ".harness/state/snapshot.json"
    meta = path.lstat()
    if not stat.S_ISREG(meta.st_mode):
        raise ValueError("expected a regular snapshot file")
    current = Snapshot(
        read_file(path), meta.st_dev, meta.st_ino, meta.st_mtime_ns, meta.st_ctime_ns
    )
    if path.with_suffix(".pending").exists():
        raise ValueError("verification left a pending snapshot")
    if unchanged is not None:
        # A failed check must preserve the previous project, even after an edit.
        if current != unchanged:
            raise ValueError("a failed check changed the snapshot")
        return current
    saved = json.loads(current.raw.decode("utf-8"), object_pairs_hook=unique_fields)
    if (
        set(saved) != {"version", "files"}
        or type(saved["version"]) is not int
        or not (3 <= saved["version"] <= 0xFFFF_FFFF)
        or (version is not None and saved["version"] != version)
        or saved["files"] != project_files(root)
    ):
        raise ValueError("expected a complete snapshot matching the project")
    return current


def check_fault(runner, kind, before, modes):
    """Check selection against the all-unit control. Retry an old false pass."""
    verdict = Verdict.DETECTED
    for mode in modes:
        code, log, elapsed = runner.verify(mode)
        found = log is not None and detected(code, log, kind)
        if mode is Mode.WIDE and not found:
            raise ValueError(f"All units missed the {kind} fault")
        before = snapshot(runner.root, unchanged=before if code else None)
        result = "detected"
        if not found:
            verdict = Verdict.MISSED
            result = (
                "missed, skipped" if log is None else "missed, only check_shell passed"
            )
        print(f"{kind}, {mode.value}: {result} in {elapsed:.2f} s")
    return verdict


def healthy(runner, label, *, version=None):
    code, log, elapsed = runner.verify(Mode.WIDE)
    check_control(code, log)
    print(f"{label}: both tests passed in {elapsed:.2f} s")
    current = snapshot(runner.root, version=version)
    if version is not None:
        return current
    runner.verify(Mode.IDLE)
    idle = snapshot(runner.root)
    if idle.raw != current.raw:
        raise ValueError("the unchanged check saved different snapshot data")
    return idle


def plant(previous, kind):
    code, log, _ = previous.verify(Mode.DEFAULT)
    if detected(code, log, kind):
        raise ValueError(
            f"previous runner detected {kind}. Use a runner that missed it"
        )
    return snapshot(previous.root, version=3)


def trial(binary, root, previous=None):
    env = {
        "HOME": str(root.parent),
        "PATH": os.environ["PATH"],
        "CARGO_HOME": str(root.parent / "cargo"),
        "RUSTUP_HOME": os.environ.get("RUSTUP_HOME", str(Path.home() / ".rustup")),
        "CARGO_NET_OFFLINE": "true",
        "GIT_CEILING_DIRECTORIES": str(root.parent),
        "GIT_CONFIG_NOSYSTEM": "1",
    }
    for key in ("RUSTUP_TOOLCHAIN", "SystemRoot", "TEMP", "TMPDIR"):
        if key in os.environ:
            env[key] = os.environ[key]

    if previous is None:
        setup(root, env)
        before = healthy(Runner(binary, root, env), "Baseline")
    verdicts = set()
    for kind, file, fault in (
        ("lint", "Cargo.toml", MANIFEST.replace('"allow"', '"deny"')),
        ("data", "shared.txt", "bad"),
    ):
        project = root if previous is None else root / kind
        candidate = Runner(binary, project, env)
        phases = [(Mode.DEFAULT, Mode.WIDE)]
        if previous is not None:
            setup(project, env)
            old = Runner(previous, project, env)
            before = healthy(old, f"{kind} baseline", version=3)
            phases.insert(0, (Mode.UPGRADE, Mode.WIDE, Mode.RETRY))
        path = project / file
        original = read_file(path)
        for modes in phases:
            path.write_text(fault)
            label = f"Repair after {kind}"
            if modes[0] is Mode.UPGRADE:
                before = plant(old, kind)
                label += " replay"
            verdicts.add(check_fault(candidate, kind, before, modes))
            path.write_bytes(original)
            before = healthy(candidate, label)
    return (
        Verdict.MISSED.value if Verdict.MISSED in verdicts else Verdict.DETECTED.value
    )


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--binary", type=Path, default=Path("runner/target/debug/harness")
    )
    parser.add_argument(
        "--previous",
        type=Path,
        help="Runner that saved false passes with snapshot version 3",
    )
    args = parser.parse_args(argv)
    try:
        for path in (args.binary, args.previous):
            if path is not None and not path.is_file():
                raise ValueError(f"No runner file at `{path}`")
        previous = args.previous.resolve() if args.previous else None
        with tempfile.TemporaryDirectory(prefix="cargo-scope-") as folder:
            return trial(
                args.binary.resolve(), Path(folder).resolve() / "project", previous
            )
    except (
        OSError,
        ValueError,
        TypeError,
        RecursionError,
        KeyError,
        subprocess.SubprocessError,
    ) as error:
        print(f"error [cargo-scope-invalid] Invalid trial: {error}", file=sys.stderr)
        print(
            "help: check the runner paths and verify the old build saved the missed faults in version 3"
            if args.previous
            else "help: check the runner path, Cargo installation and fast gate records",
            file=sys.stderr,
        )
        return 2


if __name__ == "__main__":
    sys.exit(main())
