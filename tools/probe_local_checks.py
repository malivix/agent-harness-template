"""Run the local guide examples in disposable projects with cached Python tools."""

import json
import os
import subprocess
from pathlib import Path
from tempfile import TemporaryDirectory

ROOT = Path(__file__).resolve().parents[1]
HARNESS = ROOT / "runner/target/debug/harness"


def run(root, *command, expected=0):
    result = subprocess.run(
        command,
        cwd=root,
        check=False,
        env={
            "HOME": str(root),
            "PATH": os.environ["PATH"],
            "UV_CACHE_DIR": str(Path.home() / ".cache/uv"),
            "UV_PROJECT_ENVIRONMENT": str(root.resolve() / ".venv"),
            "UV_PYTHON_INSTALL_DIR": str(Path.home() / ".local/share/uv/python"),
            "UV_PYTHON_DOWNLOADS": "never",
            "UV_NO_CONFIG": "1",
            "UV_OFFLINE": "1",
            "PIP_NO_INDEX": "1",
        },
        capture_output=True,
        text=True,
        timeout=45,
        stdin=subprocess.DEVNULL,
    )
    output = result.stdout + result.stderr
    if result.returncode != expected:
        raise RuntimeError(
            f"{command} returned {result.returncode}, expected {expected}\n{output}"
        )
    return output


def check_make(root):
    """Prove that a file called check can conceal a failed test."""
    recipe = root / "Makefile"
    recipe.write_text("check:\n\t@echo test_units\n\t@test $$(cat units) = 2\n")
    value = root / "units"
    value.write_text("2")
    check = ("make", "check")
    if run(root, *check).strip() != "test_units":
        raise RuntimeError("The initial test did not run")
    value.write_text("3")
    run(root, *check, expected=2)
    (root / "check").touch()
    if "test_units" in run(root, *check):
        raise RuntimeError("The collision did not prevent the test")
    recipe.write_text(".PHONY: check\n" + recipe.read_text())
    if "test_units" not in run(root, *check, expected=2):
        raise RuntimeError("The failure did not identify the test")
    value.write_text("2")
    if run(root, *check).strip() != "test_units":
        raise RuntimeError("The restored test did not run")
    print("make check detected the fault after the .PHONY change.")


def verify(root, types, test):
    reports = root / ".artifacts/verify"
    before = set(reports.glob("*/gate.json"))
    run(root, HARNESS, "verify", "fast", expected=int("FAIL" in (types, test)))
    (report,) = set(reports.glob("*/gate.json")) - before
    lines = json.loads(report.read_text())["lines"]
    labels = [line.partition(":")[0].split() for line in lines]
    for step, status in (("py-types", types), ("py-test", test)):
        if [row[0] for row in labels if row[1:] == [step]] != [status]:
            raise RuntimeError(f"Expected {status} for {step} in {lines}")
    return report.parent


def check_python(root):
    (root / "pyproject.toml").write_text(
        '[tool.mypy]\nstrict = true\n[project]\nname = "example"\nversion = "0.0.1"\n'
        'requires-python = ">=3.11"\n[dependency-groups]\n'
        'dev = ["mypy==2.4.1", "pytest==9.2.0"]\n'
    )
    test = root / "test_units.py"
    test.write_text(
        "import pytest\n\ndef test_units() -> None:\n"
        '    with pytest.raises(ValueError):\n        int("abc")\n'
    )
    run(root, "uv", "lock")
    run(
        root,
        HARNESS,
        "init",
        "--name",
        "sample",
        "--owner",
        "example",
        "--from",
        ROOT,
        "--packs",
        "core,python",
        "--layout",
        "folder",
        "--vcs",
        "none",
    )
    run(root, HARNESS, "tools", "install", "--tier", "fast")
    logs = verify(root, "FAIL", "PASS")
    if '"pytest"  [import-not-found]' not in (logs / "py-types.stdout").read_text():
        raise RuntimeError("Expected a missing pytest import")
    run(root, "uv", "sync", "--locked")
    verify(root, "PASS", "PASS")
    test.write_text(test.read_text().replace('int("abc")', 'int("123")'))
    logs = verify(root, "PASS", "FAIL")
    if "DID NOT RAISE" not in (logs / "py-test.stdout").read_text():
        raise RuntimeError("Expected the planted exception check to fail")
    print("uv sync --locked restored both checks. The test detected the fault.")


if __name__ == "__main__":
    for example in (check_make, check_python):
        with TemporaryDirectory() as folder:
            example(Path(folder))
