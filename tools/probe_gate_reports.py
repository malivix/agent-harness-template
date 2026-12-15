"""Compare fast summaries with the gate records in a temporary Git repository."""

import hashlib
import json
import multiprocessing
import os
import shlex
import sys
import unittest
from contextlib import ExitStack
from enum import Enum
from pathlib import Path
from tempfile import TemporaryDirectory

if __package__:
    from .bounded_output import read_output
    from .probe_feedback import fixture
    from .probe_local_checks import GIT_INIT, HARNESS, install, run
    from .probe_units import setup as setup_units
else:
    from bounded_output import read_output
    from probe_feedback import fixture
    from probe_local_checks import GIT_INIT, HARNESS, install, run
    from probe_units import setup as setup_units


def commit(root, message):
    identity = ("-c", "user.name=Trial", "-c", "user.email=t@example.invalid")
    run(root, "git", *identity, "commit", "-qm", message)


def prepare(root, *, style_options="report_only = true\n"):
    run(root, *GIT_INIT)
    fixture(root)
    (root / "src/broken").unlink()
    (root / ".gitignore").write_text(".artifacts/\n.harness/\ntarget/\n")
    (root / "harness/project.toml").write_text(
        '[workspace]\nlayout = "repo"\nvcs = "git"\ndefault_branch = "main"\n'
    )
    gates = 'version = 1\n[repo]\ndefault_branch = "main"\n'
    quality = "version = 1\n"
    for step, command, mode, options in (
        ("unit", "test ! -f broken", "gate", ""),
        ("style", "echo notice", "report", style_options),
        ("build", "true", "gate", 'when_changed = ["web/**"]\n'),
        ("audit", "true", "gate", "defer_to_ci = true\n"),
    ):
        gates += (
            f'[[fast]]\nid = "{step}"\nprogram = "sh"\nargs = ["-c", "{command}"]\n'
            f'measure = "QM-38"\ntimeout_s = 5\n{options}'
        )
        if mode == "report":
            gates += 'parser = "lines"\npattern = "^(?P<msg>notice)$"\n'
        else:
            gates += 'parser = "exit-code"\n'
        quality += (
            f'[[row]]\nqm = "QM-38"\nstep = "{step}"\ntier = "fast"\n'
            f'mode = "{mode}"\nstage = "{mode}"\nthreshold = "0"\ndirection = "down"\ntool = "sh"\n'
        )
    (root / "harness/gates.toml").write_text(gates)
    (root / "harness/quality.toml").write_text(quality)
    config = ("harness/project.toml", "harness/gates.toml", "harness/quality.toml")
    run(root, "git", "add", "--", "AGENTS.md", "CLAUDE.md", ".gitignore", *config)
    commit(root, "chore: configure the checks")
    run(root, "git", "switch", "-qc", "codex/sample")
    (root / "note").write_text("one\n")
    run(root, "git", "add", "--", "note")
    commit(root, "docs: add a note")


PROBE_SECONDS = 90
PROBE_BYTES = 4096
WORKER_SECONDS = 10
CALCULATION = """import unittest

BUILD = "{build}"


def price():
    return {amount}


class Order(unittest.TestCase):
    def test_price(self):
        self.assertEqual(price(), 12)

    def test_positive(self):
        self.assertGreater(price(), 0)
"""


class Outcome(Enum):
    PASS = "PASS"
    FAIL = "FAIL"


class Build(Enum):
    VALID = "valid"
    FAULT = "fault"
    REPAIR = "repair"

    def source(self):
        return CALCULATION.format(
            build=self.value, amount=13 if self is Build.FAULT else 12
        )


def worker_timeout(phase):
    return TimeoutError(
        f"worker {phase} exceeded `{WORKER_SECONDS} s` (R-168)\n"
        "help: check the worker traceback and available resources before retrying"
    )


def serve_test(folder, method, ready, start):
    """Import once, then wait for the coordinator to assign the run."""
    sys.dont_write_bytecode = True
    sys.path.insert(0, str(folder))
    import order_trial

    ready.set()
    if not start.wait(WORKER_SECONDS):
        raise worker_timeout("assignment")
    test = order_trial.Order(method)
    result = test.run()
    if (
        result.errors
        or result.skipped
        or result.expectedFailures
        or result.unexpectedSuccesses
        or result.testsRun != 1
    ):
        raise RuntimeError(
            "invalid test result (R-168)\nhelp: examine the worker fixture"
        )
    status = Outcome.PASS
    if result.failures:
        if "13 != 12" not in result.failures[0][1]:
            raise RuntimeError(
                "unexpected failure (R-168)\nhelp: examine the price test"
            )
        status = Outcome.FAIL
    row = [os.getpid(), order_trial.BUILD, test.id(), status.value]
    (folder / f"{os.getpid()}.json").write_text(json.dumps(row))


def stop_worker(process):
    if process.is_alive():
        process.kill()
    process.join(WORKER_SECONDS)
    if process.is_alive():
        raise worker_timeout("cleanup")
    process.close()


class WorkerPool(unittest.TestCase):
    """Give the same two tests to a mixed pool and to fresh processes."""

    def check_assignment(self, previous, current, methods, expected):
        context = multiprocessing.get_context("spawn")
        with TemporaryDirectory() as work, ExitStack() as stack:
            folder = Path(work)
            module = folder / "order_trial.py"
            start = context.Event()
            workers = []
            for build, method in zip((previous, current), methods):
                if not workers or previous is not current:
                    module.write_text(build.source())
                ready = context.Event()
                process = context.Process(
                    target=serve_test, args=(folder, method, ready, start)
                )
                process.start()
                stack.callback(stop_worker, process)
                workers.append(process)
                if not ready.wait(WORKER_SECONDS):
                    raise worker_timeout("import")
            self.assertNotEqual(workers[0].pid, workers[1].pid)
            start.set()
            for process in workers:
                process.join(WORKER_SECONDS)
                if process.is_alive():
                    raise worker_timeout("test")
                self.assertEqual(process.exitcode, 0)
            self.assertEqual(module.read_text(), current.source())
            rows = [json.loads(path.read_text()) for path in folder.glob("*.json")]
            assignments = zip(workers, (previous, current), methods, expected)
            self.assertCountEqual(
                rows,
                [
                    [worker.pid, build.value, f"order_trial.Order.{method}", outcome]
                    for worker, build, method, outcome in assignments
                ],
            )

    def test_mixed_workers(self):
        price_first = ("test_price", "test_positive")
        price_last = ("test_positive", "test_price")
        for previous, current, price_first_results, price_last_results in (
            (Build.VALID, Build.VALID, ("PASS", "PASS"), ("PASS", "PASS")),
            (Build.VALID, Build.FAULT, ("PASS", "PASS"), ("PASS", "FAIL")),
            (Build.FAULT, Build.FAULT, ("FAIL", "PASS"), ("PASS", "FAIL")),
            (Build.FAULT, Build.REPAIR, ("FAIL", "PASS"), ("PASS", "PASS")),
            (Build.REPAIR, Build.REPAIR, ("PASS", "PASS"), ("PASS", "PASS")),
        ):
            with self.subTest(previous=previous, current=current):
                self.check_assignment(
                    previous, current, price_first, price_first_results
                )
                self.check_assignment(previous, current, price_last, price_last_results)


class RetryReports(unittest.TestCase):
    def test_isolated_report_detects_failure_and_confirms_repair(self):
        self.check_reports("--isolate")

    def test_runner_assigns_a_path_for_each_export(self):
        self.check_reports("--per-run")

    def check_reports(self, mode):
        probe = Path(__file__).with_name("probe_interruption.py")
        with TemporaryDirectory() as home:
            output = read_output(
                [
                    sys.executable,
                    "-B",
                    probe,
                    "--binary",
                    HARNESS,
                    "--junit",
                    mode,
                ],
                PROBE_BYTES,
                PROBE_SECONDS,
                environment={"PATH": os.defpath, "HOME": home},
            )
        self.assertCountEqual(
            output.decode().splitlines(),
            [
                "direct junit DETECTED REPAIRED",
                "workspace junit DETECTED REPAIRED",
            ],
        )


class DeliveryInstructions(unittest.TestCase):
    def assert_ordered(self, section, *actions):
        for action in actions:
            _, match, section = section.partition(action)
            self.assertTrue(match, f"missing or out of order: {action}")

    @staticmethod
    def section(text, title):
        return text.partition(f"## {title}\n")[2].partition("\n## ")[0]

    def test_delivery_reuses_the_worktree(self):
        with TemporaryDirectory() as folder:
            root = Path(folder)
            install(root, "core")
            text = (root / ".agents/skills/ship-a-change/SKILL.md").read_text()
        self.assert_ordered(
            self.section(text, "Start"), "Reuse the existing worktree",
            "Otherwise, run `harness workon <type>/<name>`",
        )

    @staticmethod
    def installed_guide():
        with TemporaryDirectory() as folder:
            root = Path(folder)
            install(root, "core")
            return (root / ".agents/skills/ship-a-change/SKILL.md").read_text()

    def test_delivery_checks_the_final_commit_before_handover(self):
        self.assert_ordered(
            self.section(self.installed_guide(), "Check and deliver"),
            "smallest test", "Git only", "`harness verify fast`", "stage only",
            "Then commit.", "`Fails-first:`", "command and failing line",
            "clean final commit", "unchanged inputs", "`harness verify fast`",
            "`harness verify full`", "gate.json", "GIT-07", "independent review",
        )

    def test_local_git_review_does_not_require_a_pull_request(self):
        text = self.installed_guide()
        self.assert_ordered(
            self.section(text, "Check and deliver"),
            "without a remote", "Use `review-change`", "local base and head",
            "each pull request comparison", "On GitHub",
            "pull request", "Use `review-change` for the PR", "independent review",
        )
        self.assertIn("any PR", self.section(text, "Reporting"))

    def test_merge_requires_review_and_current_ci_for_both_paths(self):
        self.assert_ordered(
            self.section(self.installed_guide(), "Merge on GitHub"),
            "base and head", "independent review", "no blocker", "`required`",
            "latest", "Never override", "merge queue", "--match-head-commit",
            "`harness commit-msg <file>`", "`commit-msg: ok`", "--squash", "--match-head-commit",
        )

    def test_folder_retry_keeps_the_original_scope(self):
        with TemporaryDirectory() as folder:
            root = Path(folder)
            install(root, "core")
            text = (root / ".agents/skills/ship-a-change/SKILL.md").read_text()
        self.assert_ordered(
            self.section(text, "After an interruption"),
            "Without Git", "without the old snapshot",
            "For all layouts, [repeat in isolation](#repeat-a-disputed-check)",
            "Repeat the affected checks",
        )
        self.assert_ordered(
            self.section(text, "Repeat a disputed check"),
            "original command with all options", "--step", "--all-units",
            "Verify grouped coverage", "Local edits",
        )

    def test_folder_review_identifies_the_input_without_commits(self):
        with TemporaryDirectory() as folder:
            root = Path(folder)
            install(root, "core")
            text = (root / ".agents/skills/ship-a-change/SKILL.md").read_text()
            review = self.section(text, "Check and deliver")
            self.assert_ordered(review, "Without Git", "SHA-256", "independent review")
            report = self.section(text, "Reporting")
            self.assert_ordered(
                report, "Without Git", "before and after each run", "reviewed",
                "Repeat review and checks for changes",
                ".harness/state/snapshot.json", ".harness/state/snapshot-full.json",
                "excluded inputs", "unconfirmed",
            )
            source = root / "example.txt"
            source.write_bytes(b"first")
            run(root, HARNESS, "verify", "fast")
            source.write_bytes(b"later")
            run(root, HARNESS, "verify", "full")
            for name, data in (("snapshot.json", b"first"), ("snapshot-full.json", b"later")):
                snapshot = json.loads((root / ".harness/state" / name).read_bytes())
                self.assertEqual(snapshot["files"][source.name], hashlib.sha256(data).hexdigest())

    def test_delivery_matches_results_to_loaded_builds(self):
        with TemporaryDirectory() as folder:
            root = Path(folder)
            install(root, "core")
            text = (root / ".agents/skills/ship-a-change/SKILL.md").read_text()
        caller = text.partition("## Check and deliver")[2].partition("\n## ")[0]
        self.assertIn(
            "(#check-restored-python-inputs) if workers can reuse code", caller
        )
        self.assertIn("after a restore, rapid edits or a native rebuild", caller)
        section = text.partition("## Check restored Python inputs\n")[2].partition(
            "\n## "
        )[0]
        rebuild, start, after = section.partition("start new worker processes")
        self.assertIn("Rebuild affected native extensions", rebuild)
        self.assertTrue(start)
        self.assert_ordered(
            after,
            "fresh interpreters",
            "fork",
            "Leave shared workers running",
            "test ID and result",
            "assigned group",
            "loaded build",
            "After repair, repeat from step 1",
        )

    def test_interruption_guidance_precedes_the_retry(self):
        with TemporaryDirectory() as folder:
            root = Path(folder)
            install(root, "core")
            skills = root / ".agents/skills"
            debug = (skills / "debug-a-failure/SKILL.md").read_text()
            delivery = (skills / "ship-a-change/SKILL.md").read_text()
        before, retry, _ = debug.partition("harness verify <tier> --step <id>")
        self.assertTrue(retry)
        self.assertIn("../ship-a-change/SKILL.md#after-an-interruption", before)
        section = delivery.partition("## After an interruption\n")[2].partition("\n## ")[0]
        isolate = "isolate the inputs, build files and reports"
        repeat = "Repeat the affected checks"
        self.assertIn(isolate, section)
        self.assertIn(repeat, section)
        self.assertLess(section.index(isolate), section.index(repeat))
        for term in ("snapshot", "when_changed", "SKIP", "--all-units", "--step"):
            with self.subTest(term=term):
                self.assertIn(term, section)

        link = "ship-a-change/SKILL.md#check-test-reports"
        self.assertIn(link, before)
        self.assertIn(
            "](#check-test-reports)",
            delivery.partition("## Check restored Python inputs")[0],
        )
        checks = delivery.partition("## Check test reports\n")[2].partition("\n## ")[0]
        self.assert_ordered(
            checks,
            "before each attempt",
            "empty report folder",
            "other workers can still write",
            "only this attempt",
            "each expected test ID",
            "missing, duplicate or skipped",
            "nonzero exit",
        )

    def test_installed_reporting_fields(self):
        with TemporaryDirectory() as folder:
            root = Path(folder)
            install(root, "core")
            text = (root / ".agents/skills/ship-a-change/SKILL.md").read_text()
        reporting = text.split("## Reporting\n")[1]
        for field in ("Logs:", "gate.json", "--report-only"):
            with self.subTest(field=field):
                self.assertIn(field, text)
        fields = "head clean steps staged PASS REPORT FAIL UNKNOWN SKIP DEFER"
        for field in fields.split():
            with self.subTest(field=field):
                self.assertRegex(reporting, rf"\b{field}\b")


def gate_for(output):
    folder = Path(output.split(" skipped. Logs: ")[1].splitlines()[0])
    return json.loads((folder / "gate.json").read_bytes())


class IsolatedRepeat(unittest.TestCase):
    """Run the command that an agent gets from a core installation."""

    def setUp(self):
        folder = TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.work = Path(folder.name).resolve()
        self.source = self.work / "team project"
        self.source.mkdir()
        prepare(self.source)
        self.base = run(self.source, "git", "rev-parse", "main").strip()
        self.head = run(self.source, "git", "rev-parse", "HEAD").strip()
        template = self.work / "installed"
        template.mkdir()
        install(template, "core")
        text = (template / ".agents/skills/ship-a-change/SKILL.md").read_text()
        section = text.partition("## Repeat a disputed check\n")[2]
        self.assertIn("```sh\n", section, "missing installed repeat command")
        self.guidance = section.split("```sh\n")[0]
        self.script = section.split("```sh\n")[1].split("\n```")[0]

    def checkout(self, *, expected=0, **changes):
        settings = {
            "source": self.source, "base": self.base, "head": self.head,
            "branch": "main", "TMPDIR": self.work, **changes,
        }
        output = run(self.work, "env", *(f"{k}={v}" for k, v in settings.items()),
                     "sh", "-c", self.script, expected=expected)
        if expected:
            return None
        copy = Path(output.splitlines()[0])
        self.assertTrue(copy.is_absolute())
        self.assertEqual(copy.resolve().parent.parent, self.work)
        self.assertNotEqual(copy.resolve(), self.source)
        self.assertEqual(run(copy, "git", "rev-parse", "HEAD").strip(), settings["head"])
        self.assertEqual(run(copy, "git", "rev-parse", "origin/main").strip(), settings["base"])
        self.assertEqual(run(copy, "git", "status", "--porcelain"), "")
        return copy

    def test_repeat_uses_the_default_branch_for_change_selection(self):
        isolated = self.checkout()
        output = run(isolated, HARNESS, "verify", "fast")
        record = gate_for(output)
        self.assertIn("SKIP      build: no changed path matches", record["lines"])
        ref = run(isolated, "git", "symbolic-ref", "refs/remotes/origin/HEAD")
        self.assertEqual(ref.strip(), "refs/remotes/origin/main")

    def test_repeat_keeps_the_selected_step_and_unit_flags(self):
        source = self.work / "workspace"
        setup_units(source, ["api", "web"], 1)
        project = source / "harness/project.toml"
        project.write_text(project.read_text().replace('vcs = "none"', 'vcs = "git"'))
        (source / ".gitignore").write_text(".artifacts/\n.harness/\ntarget/\n")
        (source / "apps/web/broken").write_text("existing fault\n")
        run(source, *GIT_INIT)
        run(source, "git", "add", "--", "harness", "apps", "shared.txt", "trial.sh",
            "AGENTS.md", "CLAUDE.md", ".gitignore", "src")
        commit(source, "test: plant a failure in web")
        base = run(source, "git", "rev-parse", "main").strip()
        run(source, "git", "switch", "-qc", "codex/api")
        (source / "apps/api/part0.py").write_text("value = 9\n")
        run(source, "git", "add", "--", "apps/api/part0.py")
        commit(source, "fix: change api only")
        head = run(source, "git", "rev-parse", "HEAD").strip()
        isolated = self.checkout(source=source, base=base, head=head)
        selected = (HARNESS, "verify", "fast", "--step", "quick")
        for flags, code in (([], 0), (["--all-units"], 1)):
            output = run(isolated, *selected, *flags, expected=code)
            record = gate_for(output)
            self.assertEqual(record["steps"], ["quick"])
            self.assertTrue(any(row.startswith("PASS      quick@api:") for row in record["lines"]))
            web = [row for row in record["lines"] if "quick@web:" in row]
            if flags:
                self.assertIn("FAIL      quick@web: 1 failing findings", web)
            else:
                self.assertEqual(web, [])
        for term in ("--step", "--all-units", "gate.json", "quick@api"):
            self.assertIn(term, self.guidance)

    def test_repeat_uses_the_commit_during_a_local_repair(self):
        marker = self.source / "broken"
        marker.write_text("fault\n")
        run(self.source, "git", "add", "--", marker.name)
        commit(self.source, "test: plant a failure")
        faulty = run(self.source, "git", "rev-parse", "HEAD").strip()
        marker.unlink()
        run(self.source, HARNESS, "verify", "fast")
        isolated = self.checkout(head=faulty)
        self.assertFalse(marker.exists())
        self.assertEqual((isolated / "broken").read_text(), "fault\n")
        self.assertIn("FAIL      unit:", run(isolated, HARNESS, "verify", "fast", expected=1))

    def test_refuse_another_base_or_an_unpinned_head(self):
        for changes in ({"base": self.head}, {"branch": "missing"},
                        {"head": "origin/main"}, {"head": self.head[:10]},
                        {"base": ""}, {"head": ""}):
            with self.subTest(changes=changes):
                self.checkout(expected=1, **changes)

    def test_refuse_a_shallow_source_that_lacks_the_common_history(self):
        shallow = self.work / "shallow"
        run(self.work, "git", "clone", "-q", "--no-local", "--depth=1", self.source, shallow)
        run(shallow, "git", "branch", "main", self.head)
        self.checkout(source=shallow, base=self.head, expected=1)

    def test_refuse_a_head_from_an_unrelated_history(self):
        tree = run(self.source, "git", "rev-parse", "HEAD^{tree}").strip()
        head = run(self.source, "git", "-c", "user.name=Trial", "-c",
                   "user.email=t@example.invalid", "commit-tree", tree, "-m", "other").strip()
        run(self.source, "git", "branch", "other", head)
        self.checkout(head=head, expected=1)

    def test_repeat_stays_on_the_reviewed_head_when_the_branch_advances(self):
        marker = self.source / "broken"
        marker.write_text("later fault\n")
        run(self.source, "git", "add", "--", marker.name)
        commit(self.source, "test: change the branch after review")
        isolated = self.checkout()
        self.assertTrue(marker.exists())
        self.assertFalse((isolated / "broken").exists())
        run(isolated, HARNESS, "verify", "fast")
        self.assertIn("FAIL      unit:", run(self.source, HARNESS, "verify", "fast", expected=1))

    def test_repeat_after_a_temporary_edit_inside_the_gate(self):
        # Model a build that substitutes a local input, then restores it.
        gates = self.source / "harness/gates.toml"
        gates.write_text(gates.read_text().replace("test ! -f broken", "sh check.sh"))
        (self.source / "check.sh").write_text(
            """set -eu
if test -f .artifacts/substitute; then
    mv broken .artifacts/held
    trap 'mv .artifacts/held broken' EXIT
fi
test ! -f broken
"""
        )
        marker = self.source / "broken"
        marker.write_text("fault\n")
        run(self.source, "git", "add", "--", "broken", "check.sh", "harness/gates.toml")
        commit(self.source, "test: exercise temporary inputs")
        head = run(self.source, "git", "rev-parse", "HEAD").strip()
        scratch = self.source / ".artifacts"
        scratch.mkdir(exist_ok=True)
        (scratch / "substitute").touch()
        self.assertEqual(run(self.source, "git", "status", "--porcelain"), "")
        run(self.source, HARNESS, "verify", "fast")
        self.assertEqual(marker.read_text(), "fault\n")
        self.assertEqual(run(self.source, "git", "status", "--porcelain"), "")
        isolated = self.checkout(head=head)
        self.assertFalse((isolated / ".artifacts/substitute").exists())
        result = run(isolated, HARNESS, "verify", "fast", expected=1)
        self.assertIn("FAIL      unit:", result)

    def test_commit_all_while_git_holds_the_index_lock(self):
        hook = self.source / ".git/hooks/pre-commit"
        hook.parent.mkdir(exist_ok=True)
        hook.write_text(f"#!/bin/sh\nexec {shlex.quote(str(HARNESS))} verify fast --staged --step unit\n")
        hook.chmod(0o755)
        (self.source / "note").write_text("only this")
        run(self.source, "git", "-c", "user.name=Trial", "-c", "user.email=t@example.invalid",
            "commit", "-qam", "docs: change one tracked file")
        self.assertEqual(run(self.source, "git", "show", "HEAD:note"), "only this")
        gate, = (self.source / ".artifacts/verify").glob("*/gate.json")
        data = json.loads(gate.read_text())
        self.assertTrue(data["staged"])
        self.assertFalse(data["clean"])
        self.assertTrue(data["lines"][0].startswith("PASS      unit:"))

    def test_staged_mode_wins_over_local_filemode_setting(self):
        gates = self.source / "harness/gates.toml"
        gates.write_text(gates.read_text().replace("test ! -f broken", "test -x script"))
        script = self.source / "script"
        script.touch(mode=0o755)
        run(self.source, "git", "config", "core.filemode", "false")
        run(self.source, "git", "add", "harness/gates.toml", "script")
        run(self.source, "git", "update-index", "--chmod=-x", "--", "script")
        result = run(self.source, HARNESS, "verify", "fast", "--staged", "--step", "unit", expected=1)
        self.assertIn("FAIL      unit:", result)
        self.assertTrue(os.access(script, os.X_OK))

    def test_step_recreating_deleted_input_invalidates_private_copy(self):
        marker = self.source / "broken"
        marker.touch()
        run(self.source, "git", "add", "broken")
        commit(self.source, "test: add an input")
        gates = self.source / "harness/gates.toml"
        steps = gates.read_text().replace("test ! -f broken", "touch broken")
        steps = steps.replace('"-c", "true"', '"-c", "test -f broken"', 1)
        gates.write_text(steps.replace('when_changed = ["web/**"]', 'when_changed = ["broken"]'))
        run(self.source, "git", "rm", "broken")
        run(self.source, "git", "add", "--", "harness/gates.toml")
        (self.source / "note").write_text("private change")
        result = run(self.source, HARNESS, "verify", "fast", "--staged", expected=1)
        self.assertIn("UNKNOWN   staged:", result)
        self.assertFalse(marker.exists())
        gate, = (self.source / ".artifacts/verify").glob("*/gate.json")
        lines = json.loads(gate.read_text())["lines"]
        for step in ("unit", "build"):
            self.assertTrue(any(line.startswith(f"PASS      {step}:") for line in lines))

    def test_first_index_keeps_its_object_format(self):
        new = self.work / "first change"
        new.mkdir()
        run(new, "git", "init", "--template=", "-q", "-b", "trunk", "--object-format=sha256")
        fixture(new)
        (new / "harness/project.toml").write_text('[workspace]\nlayout="folder"\nvcs="git"\n')
        gates = new / "harness/gates.toml"
        gates.write_text(gates.read_text().replace('"-c", "true"', '"-c", "test ! -f src/broken"'))
        run(new, "git", "add", ".")
        (new / "src/broken").unlink()
        result = run(new, HARNESS, "verify", "fast", "--staged", "--step", "quick", expected=1)
        self.assertIn("FAIL      quick:", result)
        self.assertFalse((new / "src/broken").exists())

    def test_ignored_copy_cannot_replace_a_staged_deletion(self):
        gates = self.source / "harness/gates.toml"
        gates.write_text(gates.read_text().replace("test ! -f broken", "test -f broken"))
        marker = self.source / "broken"
        marker.touch()
        run(self.source, "git", "add", "--", "broken", "harness/gates.toml")
        commit(self.source, "test: require an input")
        with (self.source / ".gitignore").open("a") as ignore:
            ignore.write("broken\n")
        run(self.source, "git", "add", ".gitignore")
        run(self.source, "git", "rm", "--cached", "broken")
        result = run(self.source, HARNESS, "verify", "fast", "--staged", "--step", "unit", expected=1)
        self.assertIn("FAIL      unit:", result)
        self.assertTrue(marker.exists())

    def test_staged_report_keeps_its_records(self):
        (self.source / "broken").touch()
        run(self.source, HARNESS, "verify", "fast", "--staged", "--report-only")
        report = self.source / ".harness/out/quality-report/unit.json"
        self.assertEqual(json.loads(report.read_text()), {
            "step": "unit", "examined": 1, "state": "ok", "findings": [],
        })
        self.assertFalse(list((self.source / ".artifacts/verify").glob("*/gate.json")))

    def test_hook_index_selects_the_same_file_the_program_reads(self):
        gates = self.source / "harness/gates.toml"
        gates.write_text(gates.read_text().replace('id = "unit"', 'id = "unit"\nwhen_changed = ["broken"]'))
        run(self.source, "git", "add", "--", "harness/gates.toml")
        commit(self.source, "test: select the new file")
        run(self.source, "git", "update-ref", "refs/heads/main", "HEAD")
        (self.source / "note").write_text("two")
        run(self.source, "git", "add", "--", "note")
        commit(self.source, "docs: update the note")
        hook = ("env", "GIT_INDEX_FILE=.git/hook-index")
        run(self.source, *hook, "git", "read-tree", "HEAD")
        marker = self.source / "broken"
        marker.touch()
        run(self.source, *hook, "git", "add", "broken")
        marker.unlink()
        result = run(self.source, *hook, HARNESS, "verify", "fast", "--staged", "--step", "unit", expected=1)
        self.assertIn("FAIL      unit:", result)
        self.assertFalse(marker.exists())
        self.assertEqual(run(self.source, "git", "diff", "--cached", "--name-only"), "")
        self.assertEqual(run(self.source, *hook, "git", "diff", "--cached", "--name-only"), "broken\n")

    def test_index_changed_by_program_cannot_pass(self):
        gates = self.source / "harness/gates.toml"
        gates.write_text(gates.read_text().replace("test ! -f broken", "touch broken && git add broken"))
        run(self.source, "git", "add", "--", "harness/gates.toml")
        result = run(self.source, HARNESS, "verify", "fast", "--staged", expected=1)
        self.assertIn("UNKNOWN   staged:", result)
        run(self.source, "git", "cat-file", "-e", ":broken")
        gate, = (self.source / ".artifacts/verify").glob("*/gate.json")
        data = json.loads(gate.read_text())
        self.assertEqual(data["code"], 1)
        self.assertTrue(data["staged"])
        self.assertFalse(data["clean"])

    def test_matching_index_reuses_ignored_dependencies(self):
        cache = self.source / "target"
        cache.mkdir(exist_ok=True)
        (cache / "installed").touch()
        gates = self.source / "harness/gates.toml"
        gates.write_text(gates.read_text().replace("test ! -f broken", "test -f target/installed"))
        run(self.source, "git", "add", "--", "harness/gates.toml")
        result = run(self.source, HARNESS, "verify", "fast", "--step", "unit", "--staged")
        self.assertIn("1 passed", result)

    def test_staged_input_can_differ_from_the_file_a_program_reads(self):
        marker = self.source / "broken"
        marker.write_text("staged fault\n")
        run(self.source, "git", "add", "--", marker.name)
        command = (HARNESS, "verify", "fast", "--staged")
        self.assertIn("FAIL      unit:", run(self.source, *command, expected=1))
        compare = ("git", "diff", "--quiet", "--")
        self.assertIn(f"`{' '.join(compare)}`", self.guidance)
        self.assertEqual(run(self.source, *compare), "")
        marker.unlink()
        self.assertEqual(run(self.source, "git", "show", ":broken"), "staged fault\n")
        self.assertEqual(run(self.source, *compare, expected=1), "")
        self.assertIn("FAIL      unit:", run(self.source, *command, expected=1))
        self.assertFalse(marker.exists())
        marker.write_text(run(self.source, "git", "show", ":broken"))
        self.assertEqual(run(self.source, *compare), "")
        self.assertIn("FAIL      unit:", run(self.source, *command, expected=1))
        self.assertIn("--staged", self.guidance)
        for label in ("local", "CI", "commit"):
            self.assertIn(label, self.guidance)


class PassingFinding(unittest.TestCase):
    def test_pass_can_have_a_finding(self):
        folder = TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        root = Path(folder.name).resolve()
        prepare(root, style_options="report_only = false\n")
        output = run(root, HARNESS, "verify", "fast", "--step", "style")
        self.assertIn("1 findings on rows that do not gate", output)
        self.assertIn("style: notice", output)
        self.assertIn("1 passed, 0 failed", output)
        gate = gate_for(output)
        self.assertTrue(gate["lines"][0].startswith("PASS      style:"))
        self.assertIn("1 findings on rows that do not gate", gate["lines"][0])
        self.assertEqual(gate["steps"], ["style"])
        self.assertEqual(len(gate["lines"]), 2)
        self.assertIn(gate["lines"][-1], output.splitlines())


class GateReports(unittest.TestCase):
    def setUp(self):
        folder = TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name).resolve()
        prepare(self.root)

    def verify(self, *flags, expected=0):
        folder = self.root / ".artifacts/verify"
        before = set(folder.glob("*/gate.json"))
        head = run(self.root, "git", "rev-parse", "HEAD").strip()
        clean = not run(self.root, "git", "status", "--porcelain")
        output = run(self.root, HARNESS, "verify", "fast", *flags, expected=expected)
        (summary,) = [
            line for line in output.splitlines() if " skipped. Logs: " in line
        ]
        path = Path(summary.split(" skipped. Logs: ")[1]) / "gate.json"
        self.assertEqual(set(folder.glob("*/gate.json")) - before, {path})
        gate = json.loads(path.read_bytes())
        self.assertEqual(gate["lines"][-1], summary)
        self.assertEqual(gate["tier"], "fast")
        self.assertEqual(gate["head"], head)
        self.assertIs(type(gate["code"]), int)
        self.assertEqual(gate["code"], expected)
        self.assertIs(gate["clean"], clean)
        self.assertIs(gate["staged"], "--staged" in flags)
        steps = list(flags[1:]) if "--step" in flags else []
        self.assertEqual(gate["steps"], steps)
        if steps:
            self.assertEqual(len(gate["lines"]), 2)
        else:
            self.check_tier(gate["lines"], expected)
        if not steps or steps == ["style"]:
            findings = [
                row for row in gate["lines"] if row.startswith("REPORT    style:")
            ]
            self.assertEqual(len(findings), 1)
            self.assertTrue(findings[0].startswith("REPORT    style: 1 findings,"))
        return gate

    def check_tier(self, lines, code):
        rows = [line.partition(":")[0] for line in lines[:-1] if line[:1].isupper()]
        self.assertEqual(
            rows,
            [
                "PASS      agents-md",
                "PASS      links",
                "SKIP      generated-drift",
                "FAIL      unit" if code else "PASS      unit",
                "REPORT    style",
                "SKIP      build",
                "DEFER     audit",
            ],
        )
        self.assertIn(
            "SKIP      generated-drift: no harness/policy.toml, so harness sync is not set up",
            lines,
        )
        if code:
            self.assertTrue(
                any(
                    line.startswith(
                        "unit: the program exited with 1 and printed nothing;"
                    )
                    for line in lines
                )
            )
        self.assertIn("SKIP      build: no changed path matches", lines)
        self.assertIn("DEFER     audit: runs with --ci", lines)
        self.assertEqual(
            lines[-1].split(". Logs: ")[0],
            f"{4 - code} passed, {code} failed, 0 unknown, 1 deferred, 2 skipped",
        )

    def test_report_only_does_not_replace_a_gate(self):
        self.verify()
        paths = self.root / ".artifacts/verify"
        before = {p: p.read_bytes() for p in paths.glob("*/gate.json")}
        output = run(self.root, HARNESS, "verify", "fast", "--report-only")
        self.assertIn("REPORT", output)
        self.assertEqual({p: p.read_bytes() for p in paths.glob("*/gate.json")}, before)

    def test_same_total_different_results(self):
        passed = self.verify("--step", "unit")
        reported = self.verify("--step", "style")
        self.assertTrue(passed["lines"][0].startswith("PASS      unit:"))
        for gate in (passed, reported):
            self.assertEqual(
                gate["lines"][-1].split(". Logs: ")[0],
                "1 passed, 0 failed, 0 unknown, 0 deferred, 0 skipped",
            )

    def test_only_the_clean_complete_run_describes_the_commit(self):
        old = self.verify()
        self.assertTrue(old["clean"])
        marker = self.root / "broken"
        marker.write_text("fault\n")
        run(self.root, "git", "add", "--", marker.name)
        staged = self.verify("--staged", expected=1)
        self.assertFalse(staged["clean"])
        self.assertTrue(staged["staged"])
        self.assertEqual(staged["head"], old["head"])
        commit(self.root, "test: plant a failure")
        failed = self.verify(expected=1)
        self.assertNotEqual(failed["head"], old["head"])
        self.assertTrue(failed["clean"])
        self.assertFalse(failed["staged"])
        self.assertEqual(failed["steps"], [])
        self.assertIn("FAIL      unit: 1 failing findings", failed["lines"])
        retry = self.verify("--step", "style")
        self.assertEqual(retry["head"], failed["head"])
        self.assertTrue(retry["clean"])
        self.assertEqual(retry["steps"], ["style"])
        marker.unlink()
        local = self.verify()
        self.assertFalse(local["clean"])
        self.assertEqual(local["head"], failed["head"])
        self.assertTrue(
            any(row.startswith("PASS      unit:") for row in local["lines"])
        )
        run(self.root, "git", "add", "--", marker.name)
        commit(self.root, "test: remove the fault")
        repair = self.verify()
        self.assertTrue(repair["clean"])
        self.assertNotEqual(repair["head"], failed["head"])


if __name__ == "__main__":
    unittest.main()
