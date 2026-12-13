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
    return sorted(re.findall(r"^test (\S+) \.\.\. (.*)$", log, re.MULTILINE))


def check_pass(log, expected):
    if results(log) != expected or "error:" in log:
        raise ValueError(f"Expected only these test results: {expected}")


def detected(code, log, kind):
    if code == 0:
        check_pass(log, [ROOT_PASS])
        return False
    if code == 1:
        if (
            kind == "lint"
            and not results(log)
            and "error: unused variable: `trial_unused`" in log
        ):
            return True
        if (
            kind == "data"
            and results(log) == [MEMBER_FAIL, ROOT_PASS]
            and "shared data changed" in log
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


class Step(Enum):
    PASS = "ok"
    FAIL = "fail"
    SKIP = "skipped"


class Verdict(Enum):
    DETECTED = 0
    MISSED = 1


def check_findings(step, findings, lines):
    if step is not Step.FAIL and findings == []:
        return
    if step is Step.FAIL and isinstance(findings, list) and len(findings) == 1:
        item = findings[0]
        if (
            item["qm"] == "QM-38"
            and isinstance(item["message"], str)
            and item["message"].startswith("the program exited with 101: error")
            and f"quick: {item['message']}; {item['fix']}" in lines
        ):
            return
    raise ValueError("the findings disagree with the Cargo exit")


def check_gate(code, gate, record, mode=Mode.DEFAULT):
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
    if step is Step.SKIP and mode not in (Mode.UPGRADE, Mode.RETRY):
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
    return step


def unique_fields(pairs):
    fields = dict(pairs)
    if len(fields) != len(pairs):
        raise ValueError("duplicate field in verification evidence")
    return fields


def read_result(folder, code, mode):
    gate = json.loads(
        (folder / "gate.json").read_text(), object_pairs_hook=unique_fields
    )
    record = json.loads(
        (folder / "quality/quick.json").read_text(), object_pairs_hook=unique_fields
    )
    step = check_gate(code, gate, record, mode)
    if step is Step.SKIP:
        if any(
            (folder / name).exists()
            for name in ("quick.log", "quick.stdout", "quick.stderr")
        ):
            raise ValueError("a skipped step has program output")
        return None
    stdout = (folder / "quick.stdout").read_bytes()
    stderr = (folder / "quick.stderr").read_bytes()
    log = (folder / "quick.log").read_bytes()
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
        before = set(self.root.glob(".artifacts/verify/*/gate.json"))
        inputs = project_files(self.root)
        start = monotonic()
        run = subprocess.run(
            [self.binary, "verify", "fast", *flags],
            check=False,
            cwd=self.root,
            env=self.env,
            stdin=subprocess.DEVNULL,
            capture_output=True,
            timeout=45,
        )
        elapsed = monotonic() - start
        if project_files(self.root) != inputs:
            raise ValueError("verification changed the trial inputs")
        (path,) = set(self.root.glob(".artifacts/verify/*/gate.json")) - before
        log = read_result(path.parent, run.returncode, mode)
        return run.returncode, log, elapsed


@dataclass(frozen=True)
class Snapshot:
    raw: bytes
    device: int
    inode: int
    modified_ns: int
    changed_ns: int


def project_files(root):
    files = {}

    def unreadable(error):
        raise error

    for folder, dirs, names in os.walk(root, onerror=unreadable):
        if Path(folder) == root:
            dirs[:] = [d for d in dirs if d not in (".harness", ".artifacts", "target")]
        if any((Path(folder) / name).is_symlink() for name in dirs + names):
            raise ValueError("unexpected symlink in the trial inputs")
        for name in names:
            file = Path(folder) / name
            files[file.relative_to(root).as_posix()] = hashlib.sha256(
                file.read_bytes()
            ).hexdigest()
    return files


def snapshot(root, *, version=None, unchanged=None):
    """Check the complete fast snapshot against the small project on disk."""
    path = root / ".harness/state/snapshot.json"
    meta = path.lstat()
    if not stat.S_ISREG(meta.st_mode):
        raise ValueError("expected a regular snapshot file")
    current = Snapshot(
        path.read_bytes(), meta.st_dev, meta.st_ino, meta.st_mtime_ns, meta.st_ctime_ns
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
        or saved["version"] < 3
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
    return snapshot(runner.root, version=version)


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
        if previous is not None:
            setup(project, env)
            old = Runner(previous, project, env)
            healthy(old, f"{kind} baseline", version=3)
        path = project / file
        original = path.read_bytes()
        if previous is not None:
            path.write_text(fault)
            seed = plant(old, kind)
            verdicts.add(
                check_fault(
                    candidate, kind, seed, (Mode.UPGRADE, Mode.WIDE, Mode.RETRY)
                )
            )
            path.write_bytes(original)
            before = healthy(candidate, f"Repair after {kind} replay")
        path.write_text(fault)
        verdicts.add(check_fault(candidate, kind, before, (Mode.DEFAULT, Mode.WIDE)))
        path.write_bytes(original)
        before = healthy(candidate, f"Repair after {kind}")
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
                raise ValueError(f"No runner file at {path}")
        previous = args.previous.resolve() if args.previous else None
        with tempfile.TemporaryDirectory(prefix="cargo-scope-") as folder:
            return trial(
                args.binary.resolve(), Path(folder).resolve() / "project", previous
            )
    except (
        OSError,
        ValueError,
        TypeError,
        KeyError,
        subprocess.SubprocessError,
    ) as error:
        print(f"error [cargo-scope-invalid] Invalid trial: {error}", file=sys.stderr)
        print(
            "help: check both runner paths and use an old build that saved the missed faults in version 3",
            file=sys.stderr,
        )
        return 2


if __name__ == "__main__":
    sys.exit(main())
