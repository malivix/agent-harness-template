"""Run the local guide examples in disposable projects with cached Python tools."""

import json
import os
import re
import shlex
import stat
import subprocess
import unittest
from collections import Counter
from enum import Enum
from pathlib import Path
from tempfile import TemporaryDirectory
from typing import NamedTuple
from xml.etree import ElementTree

ROOT = Path(__file__).resolve().parents[1]
HARNESS = ROOT / "runner/target/debug/harness"
GIT_INIT = ("git", "init", "--quiet", "--template=", "-b", "main")
GIT_LITERAL = ("git", "--literal-pathspecs")
LIST_DELETED = (*GIT_LITERAL, "ls-files", "--deleted", "--")
LIST_ENTRY = (*GIT_LITERAL, "ls-files", "--stage", "--")
OBJECT_SIZE = ("git", "cat-file", "-s")
RESTORE_FILE = (*GIT_LITERAL, "checkout-index", "--")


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


def install(root, packs, *, layout="folder", vcs="none"):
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
        layout,
        "--vcs",
        vcs,
    )


def get_instruction_paths(template):
    names = {
        *(
            Path(".agents/skills") / skill / "SKILL.md"
            for skill in (
                "address-pr-comments",
                "debug-a-failure",
                "dream",
                "improve-harness",
                "review-change",
                "ship-a-change",
                "upgrade-harness",
                "write-docs",
                "write-test",
            )
        ),
        Path(".agents/skills/dream/scripts/review"),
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
        for pattern in ("*.md", "*.py", "review")
        for file in (template / group).rglob(pattern)
    }
    if sources != names:
        raise AssertionError(
            f"core paths differ (HAR-06)\nhelp: check `{sorted(sources ^ names)}` against the template"
        )
    return names


def check_contents(project, template, names):
    for name in names:
        path = project / name
        if path.is_symlink() or not path.is_file():
            raise AssertionError(
                f"expected a regular file at `{name}` (HAR-06)\nhelp: check the installed file type"
            )
        installed = path.read_bytes()
        if not installed.strip() or installed != (template / name).read_bytes():
            raise AssertionError(
                f"empty or different content at `{name}` (HAR-06)\nhelp: compare the installation with the source"
            )
    for group in ("agents", "skills"):
        link = project / ".claude" / group
        target = f"../.agents/{group}"
        if not link.is_symlink() or os.readlink(link) != target or not link.is_dir():
            raise AssertionError(
                f"invalid relative link at `.claude/{group}` (HAR-06)\nhelp: check the target `{target}`"
            )


def check_listing(project, listing, expected, state):
    results = {Path(line) for line in run(project, *listing).splitlines()}
    if results != expected:
        raise AssertionError(
            f"unexpected {state} paths (HAR-06)\nhelp: check `{sorted(results ^ expected)}` in the Git listing"
        )


def check_staging(project):
    """Test the guide command with ignored files and unstaged deletions."""
    install(project, "core")
    names = get_instruction_paths(ROOT / "template")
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
        raise AssertionError(
            "missing Git command (HAR-06)\nhelp: compare the guide with the staging trial"
        )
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
        raise AssertionError(
            f"link findings differ (QM-82)\nhelp: check the guide links for `{sorted(findings ^ names)}`"
        )
    upgrade = (HARNESS, "upgrade", "--from", ROOT)
    preview = run(project, *upgrade, "--check", expected=1)
    additions = {
        line.split(maxsplit=1)[1]
        for line in preview.splitlines()
        if line.startswith("add ")
    }
    if additions != {name.as_posix() for name in names}:
        raise AssertionError(
            f"unexpected additions (HAR-06)\nhelp: compare the missing files with the preview `{preview.strip()}`"
        )
    for name in sorted(names):
        if os.path.lexists(project / name):
            raise AssertionError(
                f"preview created `{name}` (HAR-06)\nhelp: check the upgrade plan"
            )
    run(project, *upgrade)
    check_contents(project, template, names)
    run(project, HARNESS, "check", "links")
    print(
        f"The links check found all {len(names)} missing instructions. Upgrade restored them."
    )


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


def write_python_project(root, settings=""):
    (root / "pyproject.toml").write_text(
        '[tool.mypy]\nstrict = true\n[project]\nname = "example"\nversion = "0.0.1"\n'
        'requires-python = ">=3.11"\n[dependency-groups]\n'
        'dev = ["mypy==2.4.1", "pytest==9.2.0"]\n' + settings
    )


def install_python_tools(root):
    install(root, "core,python")
    run(root, HARNESS, "tools", "install", "--tier", "fast")


def check_python(root):
    write_python_project(root)
    test = root / "test_units.py"
    test.write_text(
        "import pytest\n\ndef test_units() -> None:\n"
        '    with pytest.raises(ValueError):\n        int("abc")\n'
    )
    run(root, "uv", "lock")
    install_python_tools(root)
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


def check_quantity_results(report, folders):
    """Match the exact set of passes in the disposable project's JUnit report."""
    expected = Counter(
        (f"{folder}.test_{folder}", "test_quantity", ()) for folder in folders
    )
    actual = Counter(
        (
            case.get("classname", ""),
            case.get("name", ""),
            tuple(child.tag for child in case),
        )
        for case in ElementTree.fromstring(report).iter("testcase")
    )
    if actual != expected:
        missing = next(iter(expected - actual), None)
        extra = next(iter(actual - expected), None)
        raise AssertionError(
            f"first missing pass `{missing}`, first unexpected result `{extra}` (R-165)\n"
            "help: examine test discovery and skipped tests"
        )


def parse_consumer_command(guide):
    """Validate the guide example and return the arguments for the consumer test."""
    section = guide.partition("#### Tests for a shared Python change")[2].partition(
        "\n#"
    )[0]
    examples = re.findall(
        r"set `test_id` to the full ID, for example `([^`]+)`", section
    )
    if examples != ["consumer/test_consumer.py::test_quantity"]:
        raise AssertionError(
            "incorrect test ID (R-165)\nhelp: specify the consumer path and test name in the guide"
        )
    commands = re.findall(r"```sh\n([^`]+?)\n```", section)
    if commands != ['.venv/bin/python -m pytest -v "$test_id"']:
        raise AssertionError(
            "incorrect command (R-165)\nhelp: examine the Python guide command and its quotes"
        )
    return (*shlex.split(commands[0])[:-1], examples[0])


def check_python_consumer(root):
    """Compare default discovery with a test selected by its full ID."""
    command = parse_consumer_command((ROOT / "docs/guide/README.md").read_text())
    test_id = command[-1]
    config = root / "pyproject.toml"
    write_python_project(
        root, '[tool.pytest.ini_options]\npythonpath = ["."]\ntestpaths = ["library"]\n'
    )
    for folder, number in (("library", 2), ("consumer", 0)):
        (root / folder).mkdir()
        (root / folder / f"test_{folder}.py").write_text(
            "from shared import quantity\n\n\ndef test_quantity() -> None:\n"
            f"    assert quantity({number}) == {number}\n"
        )
    source = root / "shared.py"
    source.write_text("def quantity(value: int) -> int:\n    return value or 1\n")
    run(root, "uv", "lock")
    run(root, "uv", "sync", "--locked")
    install_python_tools(root)
    verify(root, "PASS", "PASS")
    report = root / ".harness/out/pytest.xml"
    check_quantity_results(report.read_bytes(), ["library"])
    failure = run(root, *command, expected=1)
    if f"{test_id} FAILED" not in failure or "assert 1 == 0" not in failure:
        raise AssertionError(
            "missing consumer failure (R-165)\nhelp: examine the selected test and assertion"
        )
    config.write_text(
        config.read_text().replace('["library"]', '["library", "consumer"]')
    )
    logs = verify(root, "PASS", "FAIL")
    if f"FAILED {test_id}" not in (logs / "py-test.stdout").read_text():
        raise AssertionError(
            "wrong test failure (R-165)\nhelp: examine `testpaths` and the `py-test` output"
        )
    source.write_text("def quantity(value: int) -> int:\n    return value\n")
    if f"{test_id} PASSED" not in run(root, *command):
        raise AssertionError(
            "missing consumer result (R-165)\nhelp: repeat the named test after repair"
        )
    verify(root, "PASS", "PASS")
    check_quantity_results(report.read_bytes(), ["library", "consumer"])
    print("The named test found a consumer failure that default discovery missed.")


class FileMode(Enum):
    REGULAR = "100644"
    EXECUTABLE = "100755"


class RecoveryEntry(NamedTuple):
    line: str
    mode: FileMode


def reject_empty_entry(root, file):
    """Distinguish intent to add from a staged empty file in the test repository."""
    diff = (*GIT_LITERAL, "diff", "--cached", "--no-ext-diff", "--name-status")
    visible = run(root, *diff, "--ita-visible-in-index", "--", file)
    hidden = run(root, *diff, "--ita-invisible-in-index", "--", file)
    reason = "intent to add" if visible != hidden else "empty staged file"
    raise AssertionError(
        f"{reason} for `{file}` (R-146)\nhelp: verify a project backup before recovery"
    )


def read_recovery_entry(root, file):
    """Read the identity of one nonempty, unconflicted regular file."""
    entry = run(root, *LIST_ENTRY, file)
    if re.search(r" [123]\t", entry):
        raise AssertionError(
            f"unresolved conflict for `{file}` (R-146)\nhelp: resolve the index conflict first"
        )
    if entry.startswith("120000 "):
        raise AssertionError(
            f"staged link at `{file}` (R-146)\nhelp: check the link target separately"
        )
    pattern = r"(100644|100755) ([0-9a-f]{40}(?:[0-9a-f]{24})?) 0\t"
    match = re.fullmatch(pattern + re.escape(file) + r"\n", entry)
    if not match:
        raise AssertionError(
            f"unexpected index entry for `{file}` (R-146)\nhelp: verify the staged version before recovery"
        )
    if int(run(root, *OBJECT_SIZE, match[2])) <= 0:
        reject_empty_entry(root, file)
    return RecoveryEntry(entry, FileMode(match[1]))


def check_recovered(root, file, before, content):
    """Check the recovered file against evidence from before the copy."""
    if run(root, *LIST_ENTRY, file) != before.line:
        raise AssertionError(
            f"index changed for `{file}` (R-146)\nhelp: retain both versions and compare the staged changes"
        )
    path = root / file
    mode = path.lstat().st_mode
    is_executable = bool(mode & stat.S_IXUSR)
    if not stat.S_ISREG(mode) or is_executable != (before.mode is FileMode.EXECUTABLE):
        raise AssertionError(
            f"file type or mode differs for `{file}` (R-146)\nhelp: check the project file and its execute permission"
        )
    if path.read_bytes() != content:
        raise AssertionError(
            f"content differs for `{file}` (R-146)\nhelp: compare the working copy with the saved project version"
        )


class GuideExamples(unittest.TestCase):
    def setUp(self):
        folder = TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)

    def test_instruction_recovery(self):
        check_instructions(self.root)

    def test_git_staging(self):
        check_staging(self.root)

    def test_staged_project_copy(self):
        self.check_staged_recovery("docs/product/vision.md", "add")

    def test_staged_merged_file(self):
        self.check_staged_recovery(".gitignore", "update")

    def check_staged_recovery(self, file, action):
        run(self.root, *GIT_INIT)
        install(self.root, "core", layout="repo", vcs="git")
        path = self.root / file
        content = path.read_bytes() + b"\n# Keep this project requirement.\n"
        path.write_bytes(content)
        run(self.root, "git", "add", "--", file)
        path.unlink()
        upgrade = (HARNESS, "upgrade", "--from", ROOT)
        preview = run(self.root, *upgrade, "--check", expected=1)
        self.assertIn([action, file], [row.split() for row in preview.splitlines()])
        self.assertFalse(path.exists())
        self.assertEqual(run(self.root, *LIST_DELETED, file).splitlines(), [file])
        before = read_recovery_entry(self.root, file)
        run(self.root, *RESTORE_FILE, file)
        check_recovered(self.root, file, before, content)
        plan = run(self.root, *upgrade, "--check")
        self.assertIn("upgrade: up to date", plan)
        for _ in range(2):
            run(self.root, *upgrade)
            run(self.root, HARNESS, "verify", "fast")
            check_recovered(self.root, file, before, content)
            run(self.root, *GIT_LITERAL, "diff", "--exit-code", "--", file)

    def test_literal_restore_leaves_the_other_edit_alone(self):
        run(self.root, *GIT_INIT)
        missing = self.root / "plan[1].md"
        other = self.root / "plan1.md"
        missing.write_text("Recover this version.")
        other.write_text("Old version.")
        run(self.root, "git", "add", "--", missing.name, other.name)
        missing.unlink()
        other.write_text("Keep this edit.")
        self.assertEqual(
            run(self.root, *LIST_DELETED, missing.name).splitlines(), [missing.name]
        )
        run(self.root, *RESTORE_FILE, missing.name)
        self.assertEqual(missing.read_text(), "Recover this version.")
        self.assertEqual(other.read_text(), "Keep this edit.")

    def test_recreated_file_survives_recovery(self):
        run(self.root, *GIT_INIT)
        path = self.root / "plan.md"
        path.write_text("Old version.")
        run(self.root, "git", "add", "--", path.name)
        path.unlink()
        self.assertEqual(
            run(self.root, *LIST_DELETED, path.name).splitlines(), [path.name]
        )
        path.write_text("Other writer.")
        run(self.root, *RESTORE_FILE, path.name, expected=1)
        self.assertEqual(path.read_text(), "Other writer.")

    def test_upgrade_guide_commands(self):
        guide = (ROOT / "docs/guide/README.md").read_text()
        heading = "### Recover a missing working copy from the Git index"
        section = guide.partition(heading)[2].partition("\n#")[0]
        examples = re.findall(
            r"^([0-9]+)\. [^\n]+\n(?:   [^\n]+\n)*\n```bash\n([^`]+?)\n```$",
            section,
            re.MULTILINE,
        )
        expected = [
            ("1", 'git --literal-pathspecs ls-files --deleted -- "$file"'),
            ("2", 'git --literal-pathspecs ls-files --stage -- "$file"'),
            ("3", 'git cat-file -s "$oid"'),
            ("4", 'git --literal-pathspecs checkout-index -- "$file"'),
            ("5", 'git --literal-pathspecs ls-files --stage -- "$file"'),
            ("6", 'ls -ld -- "$file"'),
        ]
        commands = [LIST_DELETED, LIST_ENTRY, OBJECT_SIZE, RESTORE_FILE, LIST_ENTRY]
        self.assertEqual(
            [tuple(shlex.split(line)[:-1]) for _, line in expected[:5]], commands
        )
        self.assertEqual(
            examples,
            expected,
            "incorrect command order or arguments (WR-11)\nhelp: check the upgrade procedure",
        )

    def test_make(self):
        check_make(self.root)

    def test_python_consumer(self):
        check_python_consumer(self.root)

    def install_consumers(self):
        write_python_project(
            self.root, '[tool.pytest.ini_options]\npythonpath = ["."]\n'
        )
        (self.root / "adapter.py").write_text(
            "from conversion import convert\n\n\n"
            "def measure(value: int) -> int:\n    return convert(value)\n"
        )
        for folder, source in (
            ("direct", "from conversion import convert"),
            ("indirect", "from adapter import measure as convert"),
        ):
            (self.root / folder).mkdir()
            (self.root / folder / f"test_{folder}.py").write_text(
                f"{source}\n\n\ndef test_quantity() -> None:\n    assert convert(3) == 30\n"
            )
        run(self.root, "uv", "lock")
        run(self.root, "uv", "sync", "--locked")
        install_python_tools(self.root)

    def read_retry_command(self):
        skill = (self.root / ".agents/skills/ship-a-change/SKILL.md").read_text()
        section = skill.partition("## Check restored Python inputs\n")[2].partition(
            "\n## "
        )[0]
        command = section.partition("```sh\n")[2].partition("\n```")[0]
        retry = (".venv/bin/python", "-B", "-m", "pytest", "-v")
        self.assertEqual(
            command,
            '(\n  cache=$(mktemp -d "${TMPDIR:-/tmp}/pycache.XXXXXXXX") &&\n'
            f'    PYTHONPYCACHEPREFIX="$cache" {" ".join(retry)} "$test_id"\n)',
        )
        return retry

    def test_python_restore(self):
        """Use the installed command after a restore that preserves size and time."""
        root = self.root
        consumers = ["direct", "indirect"]
        test_ids = [f"{folder}/test_{folder}.py::test_quantity" for folder in consumers]
        module = root / "conversion.py"

        def restore(offset):
            module.write_text(
                f"def convert(value: int) -> int:\n    return value * 10 + {offset}\n"
            )
            os.utime(module, (1700000000, 1700000000))

        def verify_passing_gate():
            report = root / ".harness/out/pytest.xml"
            report.unlink(missing_ok=True)
            verify(root, "PASS", "PASS")
            check_quantity_results(report.read_bytes(), consumers)

        restore(0)
        self.install_consumers()
        retry = self.read_retry_command()
        ordinary = parse_consumer_command((ROOT / "docs/guide/README.md").read_text())
        verify_passing_gate()
        restore(1)
        # Reproduce OQ-009 with the unchanged pack as the control.
        verify_passing_gate()
        for test_id in test_ids:
            prior = run(root, *ordinary[:-1], test_id)
            self.assertIn(f"{test_id} PASSED", prior)
        print("The default gate and ordinary commands missed both failures.")
        caches = root.resolve() / "private caches"
        caches.mkdir()

        def run_retry(test_id, expected):
            before = set(caches.iterdir())
            cache = Path(run(root, "mktemp", "-d", caches / "pycache.XXXXXXXX").strip())
            self.assertEqual(set(caches.iterdir()) - before, {cache})
            self.assertTrue(cache.is_dir())
            self.assertEqual(stat.S_IMODE(cache.stat().st_mode) & 0o077, 0)
            return run(
                root,
                "env",
                f"PYTHONPYCACHEPREFIX={cache}",
                *retry,
                test_id,
                expected=expected,
            )

        for test_id in test_ids:
            failure = run_retry(test_id, expected=1)
            self.assertIn(f"{test_id} FAILED", failure)
            self.assertIn("assert 31 == 30", failure)
        restore(0)
        for test_id in test_ids:
            self.assertIn(f"{test_id} PASSED", run_retry(test_id, expected=0))
        verify_passing_gate()
        print(
            "The private caches exposed both failures. Both tests passed after repair."
        )

    def test_python(self):
        check_python(self.root)


if __name__ == "__main__":
    unittest.main()
