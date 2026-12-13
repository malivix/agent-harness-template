"""Run the local guide examples in disposable projects with cached Python tools."""

import json
import os
import re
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


def install(root, packs):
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
        packs,
        "--layout",
        "folder",
        "--vcs",
        "none",
    )


def get_instruction_paths(template):
    names = {
        *(
            Path(".agents/skills") / skill / "SKILL.md"
            for skill in (
                "address-pr-comments",
                "debug-a-failure",
                "improve-harness",
                "review-change",
                "ship-a-change",
                "upgrade-harness",
                "write-docs",
                "write-test",
            )
        ),
        Path(".agents/agents/fresh-reader.md"),
        Path(".agents/agents/reviewer.md"),
        Path(".claude/rules/dependencies.md"),
        Path(".claude/rules/docs.md"),
        Path(".claude/rules/harness.md"),
        Path(".claude/rules/tests.md"),
    }
    sources = {
        file.relative_to(template)
        for group in (".agents/skills", ".agents/agents", ".claude/rules")
        for file in (template / group).rglob("*.md")
    }
    if sources != names:
        raise RuntimeError(
            f"Check the core instruction list: {sorted(sources ^ names)}"
        )
    return names


def check_contents(project, template, names):
    for name in names:
        installed = (project / name).read_bytes()
        if not installed.strip() or installed != (template / name).read_bytes():
            raise RuntimeError(f"Check the installation and source of {name}")
    for group in ("agents", "skills"):
        link = project / ".claude" / group
        if (
            not link.is_symlink()
            or link.resolve() != (project / ".agents" / group).resolve()
        ):
            raise RuntimeError(f"Check the target of .claude/{group}")


def check_listing(project, listing, expected, state):
    results = {Path(line) for line in run(project, *listing).splitlines()}
    if results != expected:
        raise RuntimeError(
            f"Check {state} paths in the Git listing: {sorted(results ^ expected)}"
        )


def check_staging(project, names):
    """Test the guide command with ignored files and unstaged deletions."""
    listing = (
        "git",
        "ls-files",
        "--modified",
        "--others",
        "--",
        ".agents",
        ".claude/agents",
        ".claude/skills",
        ".claude/rules",
    )
    guide = (project / "docs/runbooks/install-harness.md").read_text()
    if f"`{' '.join(listing)}`" not in guide:
        raise RuntimeError("The Git command differs from the installation guide")
    paths = names | {Path(".claude/agents"), Path(".claude/skills")}
    run(project, "git", "init", "--quiet", "--template=")
    (project / ".git/info").mkdir(exist_ok=True)
    (project / ".git/info/exclude").write_text(".agents/\n.claude/\n")
    check_listing(project, listing, paths, "ignored")
    run(project, "git", "add", "--force", "--", *sorted(paths))
    check_listing(project, listing, set(), "staged")
    for path in paths:
        (project / path).unlink()
    check_listing(project, listing, paths, "deleted")
    print(f"Git reported all {len(paths)} paths in both trials.")


def check_instructions(folder):
    """Test the installation procedure in a disposable project."""
    project = folder / "project"
    project.mkdir()
    install(project, "core")
    template = ROOT / "template"
    names = get_instruction_paths(template)
    check_contents(project, template, names)
    run(project, HARNESS, "check", "links")
    for name in sorted(names):
        saved = folder / "saved" / name
        saved.parent.mkdir(parents=True, exist_ok=True)
        (project / name).rename(saved)
    report = run(project, HARNESS, "check", "links", expected=1)
    findings = {
        Path(target)
        for target in re.findall(
            r"^docs/runbooks/install-harness[.]md:[0-9]+: links: the link target `\.\./\.\./([^`]+)` does not exist;",
            report,
            re.MULTILINE,
        )
    }
    if findings != names:
        raise RuntimeError(f"Unexpected link results: {sorted(findings ^ names)}")
    upgrade = (HARNESS, "upgrade", "--from", ROOT)
    preview = run(project, *upgrade, "--check", expected=1)
    additions = {
        line.split(maxsplit=1)[1]
        for line in preview.splitlines()
        if line.startswith("add ")
    }
    if additions != {name.as_posix() for name in names}:
        raise RuntimeError(f"Unexpected additions in the upgrade preview: {preview}")
    if any((project / name).exists() for name in names):
        raise RuntimeError("The preview restored an instruction")
    run(project, *upgrade)
    check_contents(project, template, names)
    run(project, HARNESS, "check", "links")
    print(
        f"The links check found all {len(names)} missing instructions. Upgrade restored them."
    )
    check_staging(project, names)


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
    install(root, "core,python")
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
    for example in (check_instructions, check_make, check_python):
        with TemporaryDirectory() as folder:
            example(Path(folder))
