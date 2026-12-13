"""Check whether a root package hides shared inputs from a member.

Run python3 -B tools/probe_cargo_scope.py with a local runner and Cargo.
Use --previous OLD to replay each missed fault from a version 3 snapshot.
After each repair, repeat the edit with the new runner.
Exit 0 means both faults were detected, 1 means a missed fault and 2 means
invalid evidence. This optional trial uses a temporary folder without Git.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import stat
import subprocess
import sys
import tempfile
from dataclasses import dataclass
from enum import Enum
from pathlib import Path
from time import monotonic

if __package__:
    from .cargo_scope_output import (
        TrialError,
        Verdict,
        cargo_errors,
        check_control,
        fault_verdict,
    )
    from .probe_feedback import fixture
else:
    from cargo_scope_output import (
        TrialError,
        Verdict,
        cargo_errors,
        check_control,
        fault_verdict,
    )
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


def setup(root, environment):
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
        env=environment,
        check=True,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
        timeout=30,
    )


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


def check_findings(step, findings, lines):
    diagnostics = [line for line in lines if line.lstrip().startswith("quick:")]
    if step is not Step.FAIL and findings == [] and not diagnostics:
        return
    if step is Step.FAIL and isinstance(findings, list) and len(findings) == 1:
        item = findings[0]
        if (
            isinstance(item, dict)
            and set(item) == {"qm", "path", "line", "limit", "value", "message", "fix"}
            and item["qm"] == "QM-38"
            and isinstance(item.get("fix"), str)
            and item["fix"].strip()
            and all(
                item.get(field) is None for field in ("path", "line", "limit", "value")
            )
            and isinstance(item["message"], str)
            and item["message"].startswith("the program exited with 101: error")
            and diagnostics == [f"quick: {item['message']}; {item['fix']}"]
        ):
            return
    raise TrialError("the findings disagree with the Cargo exit")


def check_rows(gate, folder, step):
    """Compare every gate line with this project's four steps in execution order."""
    advisory = "advisory: no VCS, policy not pinned"
    if gate["advisory"] != advisory:
        raise TrialError("expected the advisory for this project without Git")
    passed, failed, skipped = {
        Step.PASS: (3, 0, 1),
        Step.FAIL: (2, 1, 1),
        Step.SKIP: (2, 0, 2),
    }[step]
    quick = {
        Step.PASS: "PASS quick: 1 examined",
        Step.FAIL: "FAIL quick: 1 failing findings",
        Step.SKIP: "SKIP quick: no unit selected",
    }[step]
    expected = [
        "PASS agents-md: 2 examined",
        "PASS links: 2 examined",
        "SKIP generated-drift: no harness/policy.toml, so harness sync is not set up",
        quick,
    ]
    lines = gate["lines"]
    if step is Step.FAIL:
        expected.extend(
            [
                next(line for line in lines if line.startswith("quick:")),
                f"log: {folder / 'quick.log'}",
            ]
        )
    expected.append(
        f"{passed} passed, {failed} failed, 0 unknown, 0 deferred, {skipped} skipped. Logs: {folder}; {advisory}"
    )
    actual = []
    for line in lines:
        if line.startswith(("PASS ", "SKIP ", "FAIL ")):
            line = re.sub(r"^(PASS|SKIP|FAIL) +", r"\1 ", line)
        if line.startswith("PASS "):
            match = re.fullmatch(r"(PASS .+ examined) in [0-9]+[.][0-9] s", line)
            if not match:
                raise TrialError("the gate and step results do not agree")
            line = match[1]
        actual.append(line)
    if actual != expected:
        raise TrialError("the gate and step results do not agree")


def check_gate(code, gate, record, folder, mode=Mode.DEFAULT):
    lines = gate["lines"]
    if not isinstance(lines, list) or not all(
        isinstance(line, str) and line.splitlines() == [line] for line in lines
    ):
        raise TrialError("Expected a list of gate lines")
    step = Step(record["state"])
    if (
        set(gate)
        != {"tier", "head", "clean", "code", "lines", "steps", "staged", "advisory"}
        or set(record) != {"step", "examined", "state", "findings"}
        or type(gate["code"]) is not int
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
        raise TrialError("expected a complete fast check without Git")
    if mode is Mode.IDLE and step is not Step.SKIP:
        raise TrialError("the candidate could not reuse its own snapshot")
    if step is Step.SKIP and mode not in (Mode.UPGRADE, Mode.RETRY, Mode.IDLE):
        raise TrialError("unexpected skip outside replay")
    check_findings(step, record["findings"], lines)
    check_rows(gate, folder, step)
    return step


def unique_fields(pairs):
    fields = dict(pairs)
    if len(fields) != len(pairs):
        raise TrialError("duplicate field in verification evidence")
    return fields


# Bound individual inputs in this two-package fixture. No project gate uses this limit.
MAX_BYTES = 1024 * 1024
MAX_ENTRIES = 128


def read_file(path):
    metadata = path.lstat()
    if (
        not stat.S_ISREG(metadata.st_mode)
        or metadata.st_nlink != 1
        or path.resolve(strict=True) != path.absolute()
    ):
        raise TrialError("expected a regular trial file")
    with path.open("rb") as stream:
        raw = stream.read(MAX_BYTES + 1)
    if len(raw) > MAX_BYTES:
        raise TrialError("trial file exceeds one MiB")
    return raw


def decode_record(raw):
    return json.loads(raw.decode("utf-8"), object_pairs_hook=unique_fields)


@dataclass(frozen=True)
class ProgramFiles:
    """An absent file and an empty file have different meanings."""

    stdout: bytes | None
    stderr: bytes | None
    log: bytes | None
    failures: bytes | None


def check_output(step, files, *, message=None, detail=None):
    if step is Step.FAIL:
        if files.failures is None or not detail:
            raise TrialError("missing final failure record")
        failures = decode_record(files.failures)
        if failures != [{"step": "quick", "state": "fail", "detail": detail}]:
            raise TrialError("the final failure record differs from the gate")
    elif files.failures is not None:
        raise TrialError("unexpected failure record for a successful run")
    stdout, stderr, log = files.stdout, files.stderr, files.log
    if step is Step.SKIP:
        if any(data is not None for data in (stdout, stderr, log)):
            raise TrialError("a skipped step has program output")
        return None
    if stdout is None or not stderr or log != stdout + b"--- stderr ---\n" + stderr:
        raise TrialError("the log differs from the program output")
    if step is Step.FAIL:
        error = next(iter(cargo_errors(stderr.decode())), None)
        if not error or message != f"the program exited with 101: {error}":
            raise TrialError("the finding differs from the first Cargo error")
    return log.decode()


def read_optional(path):
    try:
        return read_file(path)
    except FileNotFoundError:
        return None


def read_result(folder, code, mode):
    gate = decode_record(read_file(folder / "gate.json"))
    record = decode_record(read_file(folder / "quality/quick.json"))
    step = check_gate(code, gate, record, folder, mode)
    read_stream = read_optional if step is Step.SKIP else read_file
    read_failures = read_file if step is Step.FAIL else read_optional
    files = ProgramFiles(
        read_stream(folder / "quick.stdout"),
        read_stream(folder / "quick.stderr"),
        read_stream(folder / "quick.log"),
        read_failures(folder / "failures.json"),
    )
    if step is Step.FAIL:
        detail = next(line for line in gate["lines"] if line.startswith("quick:"))
        return check_output(
            step, files, message=record["findings"][0]["message"], detail=detail
        )
    return check_output(step, files)


@dataclass(frozen=True)
class Runner:
    binary: Path
    root: Path
    environment: dict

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
            env=self.environment,
            stdin=subprocess.DEVNULL,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
            timeout=45,
        )
        elapsed = monotonic() - start
        if project_files(self.root) != inputs:
            raise TrialError("verification changed the trial inputs")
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
                raise TrialError("too many entries for this trial")
            yield Path(entry.path)


def project_files(root):
    files = {}
    pending = [root]
    budget = MAX_ENTRIES
    while pending:
        for file in entries(pending.pop()):
            budget -= 1
            if budget < 0:
                raise TrialError("too many project inputs for this trial")
            if file.is_symlink():
                raise TrialError("unexpected symlink in the trial inputs")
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
    metadata = path.lstat()
    if not stat.S_ISREG(metadata.st_mode):
        raise TrialError("expected a regular snapshot file")
    current = Snapshot(
        read_file(path),
        metadata.st_dev,
        metadata.st_ino,
        metadata.st_mtime_ns,
        metadata.st_ctime_ns,
    )
    try:
        path.with_suffix(".pending").lstat()
    except FileNotFoundError:
        is_pending = False
    else:
        is_pending = True
    inputs = project_files(root) if unchanged is None else None
    return check_snapshot(
        current, inputs, is_pending=is_pending, version=version, unchanged=unchanged
    )


def check_snapshot(current, inputs, *, is_pending, version=None, unchanged=None):
    if is_pending:
        raise TrialError("verification left a pending snapshot")
    if unchanged is not None:
        # A failed check must preserve the previous project, even after an edit.
        if current != unchanged:
            raise TrialError("a failed check changed the snapshot")
        return current
    saved = decode_record(current.raw)
    if (
        not isinstance(inputs, dict)
        or not isinstance(saved, dict)
        or set(saved) != {"version", "files"}
        or type(saved["version"]) is not int
        or not (3 <= saved["version"] <= 0xFFFF_FFFF)
        or (version is not None and saved["version"] != version)
        or saved["files"] != inputs
    ):
        raise TrialError("expected a complete snapshot matching the project")
    return current


def check_fault(runner, kind, before, modes):
    """Check selection against the all-unit control. Retry an old false pass."""
    verdict = Verdict.DETECTED
    for mode in modes:
        code, log, elapsed = runner.verify(mode)
        result = fault_verdict(code, log, kind, root=runner.root)
        if mode is Mode.WIDE and result is Verdict.MISSED:
            raise TrialError(f"All units missed the {kind} fault")
        before = snapshot(runner.root, unchanged=before if code else None)
        description = "detected"
        if result is Verdict.MISSED:
            verdict = Verdict.MISSED
            description = (
                "missed, skipped" if log is None else "missed, only check_shell passed"
            )
        print(f"{kind}, {mode.value}: {description} in {elapsed:.2f} s")
    return verdict


def healthy(runner, label, *, version=None):
    code, log, elapsed = runner.verify(Mode.WIDE)
    check_control(code, log, root=runner.root)
    print(f"{label}: both tests passed in {elapsed:.2f} s")
    current = snapshot(runner.root, version=version)
    if version is not None:
        return current
    runner.verify(Mode.IDLE)
    idle = snapshot(runner.root)
    if idle.raw != current.raw:
        raise TrialError("the unchanged check saved different snapshot data")
    return idle


def plant(previous, kind):
    code, log, _ = previous.verify(Mode.DEFAULT)
    if fault_verdict(code, log, kind, root=previous.root) is Verdict.DETECTED:
        raise TrialError(
            f"previous runner detected {kind}. Use a runner that missed it"
        )
    return snapshot(previous.root, version=3)


def trial(binary, root, previous=None):
    environment = {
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
            environment[key] = os.environ[key]

    if previous is None:
        setup(root, environment)
        before = healthy(Runner(binary, root, environment), "Baseline")
    verdicts = set()
    for kind, file, fault in (
        ("lint", "Cargo.toml", MANIFEST.replace('"allow"', '"deny"')),
        ("data", "shared.txt", "bad"),
    ):
        project = root if previous is None else root / kind
        candidate = Runner(binary, project, environment)
        phases = [(Mode.DEFAULT, Mode.WIDE)]
        if previous is not None:
            setup(project, environment)
            old = Runner(previous, project, environment)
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
    return trial_verdict(verdicts).value


def trial_verdict(verdicts):
    """One missed check invalidates a claim of complete detection."""
    if not verdicts:
        raise TrialError("no selection results")
    return Verdict.MISSED if Verdict.MISSED in verdicts else Verdict.DETECTED


def report_invalid(error):
    """Report the existing exit code. Keep untrusted paths and tool output private."""
    reason = "invalid verification evidence"
    remedy = "check the saved records and use the Rust version in the trial"
    if isinstance(error, TrialError):
        reason = str(error)
        remedy = (
            "check the runner paths, the old snapshot and the expected trial output"
        )
    elif isinstance(error, FileNotFoundError):
        name = Path(error.filename).name if error.filename else ""
        if name in {
            "failures.json",
            "gate.json",
            "quick.json",
            "quick.stdout",
            "quick.stderr",
            "quick.log",
            "snapshot.json",
        }:
            reason = f"missing trial record `{name}`"
            remedy = "check that the runner saves the complete verification records"
        else:
            reason = "missing program or project file"
            remedy = "check the runner path, Cargo installation and project inputs"
    elif isinstance(error, subprocess.TimeoutExpired):
        reason = "the trial command timed out"
        remedy = "check the build time and repeat the trial on an idle host"
    elif isinstance(error, subprocess.CalledProcessError):
        reason = "Cargo could not create the lock file"
        remedy = "check the offline Cargo installation and pinned Rust toolchain"
    elif isinstance(error, OSError):
        reason = "cannot run the command or read the trial files"
        remedy = "check executable permissions and access to the temporary folder"
    print(f"error [2] Invalid trial: {reason}", file=sys.stderr)
    print(f"help: {remedy}", file=sys.stderr)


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
                raise TrialError("No runner file")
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
        report_invalid(error)
        return 2


if __name__ == "__main__":
    sys.exit(main())
