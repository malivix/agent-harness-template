"""Keep example commands inside their disposable project."""

import json
import os
import shutil
import subprocess
import sys
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory

if __package__:
    from . import probe_local_checks as probe
else:
    import probe_local_checks as probe


class PythonConsumerTest(unittest.TestCase):
    def test_one_passing_name_cannot_cover_two_packages(self):
        report = '<testsuite><testcase classname="library.test_library" name="test_quantity"/></testsuite>'
        with self.assertRaisesRegex(AssertionError, "consumer.test_consumer"):
            probe.check_quantity_results(report, ["library", "consumer"])

    def test_skipped_consumer_is_not_a_pass(self):
        report = (
            '<testsuite><testcase classname="consumer.test_consumer" name="test_quantity">'
            "<skipped/></testcase></testsuite>"
        )
        with self.assertRaisesRegex(AssertionError, "consumer.test_consumer"):
            probe.check_quantity_results(report, ["consumer"])

    def test_missing_result_does_not_list_unrelated_passes(self):
        report = '<testsuite><testcase classname="library.test_library" name="test_quantity"/></testsuite>'
        with self.assertRaises(AssertionError) as problem:
            probe.check_quantity_results(report, ["library", "orders"])
        self.assertIn("orders.test_orders", str(problem.exception))
        self.assertNotIn("library.test_library", str(problem.exception))

    def test_guide_cannot_substitute_the_passing_library_test(self):
        guide = (probe.ROOT / "docs/guide/README.md").read_text()
        changed = guide.replace("consumer/test_consumer.py", "library/test_library.py")
        with self.assertRaisesRegex(AssertionError, "test ID"):
            probe.parse_consumer_command(changed)

    def test_guide_preserves_quotes_around_the_test_id(self):
        guide = (probe.ROOT / "docs/guide/README.md").read_text()
        changed = guide.replace('"$test_id"', "$test_id")
        with self.assertRaisesRegex(AssertionError, "incorrect command"):
            probe.parse_consumer_command(changed)

    def test_guide_runs_the_affected_test_by_id(self):
        guide = (probe.ROOT / "docs/guide/README.md").read_text()
        self.assertEqual(
            probe.parse_consumer_command(guide),
            (
                ".venv/bin/python",
                "-m",
                "pytest",
                "-v",
                "consumer/test_consumer.py::test_quantity",
            ),
        )


class IndexRecoveryTest(unittest.TestCase):
    def setUp(self):
        folder = TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.file = "plan[1] local.md"
        self.path = self.root / self.file
        self.original = b"First decision.\n"
        probe.run(self.root, *probe.GIT_INIT)
        self.path.write_bytes(self.original)

    def stage(self, *options):
        probe.run(self.root, *probe.GIT_LITERAL, "add", *options, "--", self.file)
        self.path.unlink()

    def test_unrelated_staging_keeps_an_executable_copy_valid(self):
        self.stage("--chmod=+x")
        before = probe.read_recovery_entry(self.root, self.file)
        self.assertEqual(before.mode.value, "100755")
        (self.root / "other.md").write_text("Separate change.")
        probe.run(self.root, "git", "add", "--", "other.md")
        probe.run(self.root, *probe.RESTORE_FILE, self.file)
        probe.check_recovered(self.root, self.file, before, self.original)
        self.assertEqual(self.path.read_bytes(), self.original)
        self.assertEqual(self.path.stat().st_mode & 0o100, 0o100)

    def test_mode_change_is_visible_with_matching_content(self):
        self.stage()
        before = probe.read_recovery_entry(self.root, self.file)
        self.path.write_bytes(self.original)
        self.stage("--chmod=+x")
        probe.run(self.root, *probe.RESTORE_FILE, self.file)
        self.assertEqual(self.path.read_bytes(), self.original)
        with self.assertRaisesRegex(AssertionError, "index changed"):
            probe.check_recovered(self.root, self.file, before, self.original)

    def test_empty_blob_has_no_recoverable_content(self):
        self.path.write_bytes(b"")
        self.stage()
        with self.assertRaisesRegex(AssertionError, "empty staged file"):
            probe.read_recovery_entry(self.root, self.file)

    def test_conflict_requires_resolution(self):
        self.stage()
        tree = probe.run(self.root, "git", "write-tree").strip()
        self.path.write_bytes(b"Our decision.\n")
        self.stage()
        ours = probe.run(self.root, "git", "write-tree").strip()
        self.path.write_bytes(b"Their decision.\n")
        self.stage()
        theirs = probe.run(self.root, "git", "write-tree").strip()
        probe.run(self.root, "git", "read-tree", ours)
        probe.run(self.root, "git", "read-tree", "-m", tree, ours, theirs)
        with self.assertRaisesRegex(AssertionError, "unresolved conflict"):
            probe.read_recovery_entry(self.root, self.file)

    def test_intent_to_add_has_no_saved_content(self):
        self.stage("--intent-to-add")
        with self.assertRaisesRegex(AssertionError, "intent to add"):
            probe.read_recovery_entry(self.root, self.file)

    def test_link_to_the_original_is_not_a_regular_copy(self):
        self.stage()
        before = probe.read_recovery_entry(self.root, self.file)
        source = self.root / "source"
        source.write_bytes(self.original)
        self.path.symlink_to(source)
        with self.assertRaisesRegex(AssertionError, "file type"):
            probe.check_recovered(self.root, self.file, before, self.original)

    def test_index_link_is_not_a_regular_entry(self):
        self.path.unlink()
        self.path.symlink_to("source")
        self.stage()
        with self.assertRaisesRegex(AssertionError, "staged link"):
            probe.read_recovery_entry(self.root, self.file)

    def test_execute_bit_differs_only_in_the_working_copy(self):
        self.stage()
        before = probe.read_recovery_entry(self.root, self.file)
        probe.run(self.root, *probe.RESTORE_FILE, self.file)
        self.path.chmod(0o755)
        with self.assertRaisesRegex(AssertionError, "file type"):
            probe.check_recovered(self.root, self.file, before, self.original)

    def test_changed_content_with_the_same_length(self):
        self.stage()
        before = probe.read_recovery_entry(self.root, self.file)
        self.path.write_bytes(b"Later decision.\n")
        self.stage()
        probe.run(self.root, *probe.RESTORE_FILE, self.file)
        self.assertEqual(self.path.stat().st_size, len(self.original))
        with self.assertRaisesRegex(AssertionError, "index changed"):
            probe.check_recovered(self.root, self.file, before, self.original)

    def test_index_returns_to_the_first_version_after_copy(self):
        original_id = probe.run(
            self.root, "git", "hash-object", "--no-filters", "--", self.file
        ).strip()
        self.stage()
        before = probe.read_recovery_entry(self.root, self.file)
        self.path.write_bytes(b"Later decision.\n")
        self.stage()
        probe.run(self.root, *probe.RESTORE_FILE, self.file)
        probe.run(
            self.root,
            "git",
            "update-index",
            "--cacheinfo",
            "100644",
            original_id,
            self.file,
        )
        self.assertEqual(probe.read_recovery_entry(self.root, self.file), before)
        with self.assertRaisesRegex(AssertionError, "content differs"):
            probe.check_recovered(self.root, self.file, before, self.original)


class InstructionTest(unittest.TestCase):
    def setUp(self):
        folder = TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.project = Path(folder.name).resolve() / "project"
        self.template = self.project.parent / "template"
        self.name = Path(".claude/rules/docs.md")
        self.rule = self.project / self.name
        self.source = self.template / self.name
        for file in (self.rule, self.source):
            file.parent.mkdir(parents=True)
            file.write_text("Local documentation rules.\n")
        for group in ("agents", "skills"):
            (self.project / ".agents" / group).mkdir(parents=True)
            (self.project / ".claude" / group).symlink_to(f"../.agents/{group}")
        probe.check_contents(self.project, self.template, {self.name})

    def test_absolute_link_back_to_the_checkout_is_invalid(self):
        link = self.project / ".claude/skills"
        link.unlink()
        link.symlink_to(self.project / ".agents/skills")
        with self.assertRaisesRegex(AssertionError, "relative link"):
            probe.check_contents(self.project, self.template, {self.name})

    def test_link_to_the_same_content_is_not_a_rule_file(self):
        self.rule.unlink()
        self.rule.symlink_to(self.source)
        with self.assertRaisesRegex(AssertionError, "regular file"):
            probe.check_contents(self.project, self.template, {self.name})

    def test_directory_is_not_a_rule_file(self):
        self.rule.unlink()
        self.rule.mkdir()
        (self.rule / "note.txt").touch()
        with self.assertRaisesRegex(AssertionError, "regular file"):
            probe.check_contents(self.project, self.template, {self.name})


class LocalChecksTest(unittest.TestCase):
    def test_inherited_settings_cannot_redirect_the_sync(self):
        with TemporaryDirectory() as test, TemporaryDirectory() as other:
            overrides = dict.fromkeys(
                (
                    "UV_PROJECT_ENVIRONMENT",
                    "UV_PROJECT",
                    "UV_DIRECTORY",
                    "VIRTUAL_ENV",
                    "UV_CONFIG_FILE",
                    "MAKEFLAGS",
                    "MAKEFILES",
                    "PYTHONPATH",
                ),
                other,
            )
            root = Path(test).resolve()
            driver = (
                "import sys; from pathlib import Path; from probe_local_checks import run; "
                "print(run(Path(sys.argv[1]), sys.executable, '-I', '-c', sys.argv[2]))"
            )
            report = "import json, os; print(json.dumps(dict(os.environ)))"
            result = subprocess.run(
                [sys.executable, "-B", "-c", driver, str(root), report],
                cwd=Path(__file__).resolve().parent,
                env={"PATH": os.environ["PATH"], **overrides},
                capture_output=True,
                text=True,
                timeout=10,
                check=True,
            )
            env = json.loads(result.stdout)
            self.assertEqual(env["UV_PROJECT_ENVIRONMENT"], str(root / ".venv"))
            self.assertFalse(
                set(overrides).intersection(env) - {"UV_PROJECT_ENVIRONMENT"}
            )
            self.assertEqual(env["UV_OFFLINE"], "1")
            self.assertEqual(env["UV_NO_CONFIG"], "1")


class ReviewRepository(unittest.TestCase):
    """Create a disposable repository for a review example."""

    def setUp(self):
        folder = TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name).resolve()
        self.repository = self.root / "source"
        self.repository.mkdir()
        probe.run(self.repository, *probe.GIT_INIT)

    def run_git(self, *arguments):
        return probe.run(self.repository, "git", *arguments).strip()


class ReviewQuoteTest(ReviewRepository):
    """Use the installed procedure's shell example without invoking an agent."""

    def setUp(self):
        super().setUp()
        self.file = "rule [1].md"
        self.commit("first", "private text\nremove this\n")
        self.run_git("branch", "topic")
        self.base = self.commit("later", "remove this\n")
        self.run_git("switch", "-q", "topic")
        self.head = self.commit("proposed", "same\nprivate text\nsame\nnew [1]\\name\n")
        (self.repository / self.file).write_text("new [1]\\name\n")

    def commit(self, title, content):
        (self.repository / self.file).write_text(content)
        (self.repository / "rule 1.md").write_text("remove this\nnew [1]\\name\n")
        self.run_git("--literal-pathspecs", "add", "--", self.file, "rule 1.md")
        self.run_git(
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
            "commit",
            "-qm",
            title,
        )
        return self.run_git("rev-parse", "HEAD")

    def locate(self, quote, side="head", **values):
        skill = probe.ROOT / "template/.agents/skills/review-change/SKILL.md"
        text = skill.read_text().partition("## Locate a quote")[2]
        script = text.partition("```sh\n")[2].partition("\n```")[0]
        self.assertTrue(script, "missing quote lookup in the review procedure")
        inputs = {
            "base": self.base,
            "head": self.head,
            "review": str(self.root),
            "file": self.file,
            "quote": quote,
            "side": side,
        }
        result = subprocess.run(
            ["/bin/sh", "-c", script],
            cwd=self.repository,
            check=False,
            env={
                "PATH": os.defpath,
                "HOME": str(self.root),
                "LC_ALL": "C",
                **inputs,
                **values,
            },
            stdin=subprocess.DEVNULL,
            capture_output=True,
            text=True,
            timeout=10,
        )
        self.assertNotIn("private text", result.stdout + result.stderr)
        self.assertEqual(list(self.root.glob("quote.*")), [])
        return result.returncode, result.stdout

    def test_find_the_committed_line_after_the_working_copy_changed(self):
        self.assertEqual(self.locate("new [1]\\name"), (0, "line 4\n"))

    def test_use_the_merge_base_for_deletions(self):
        self.assertEqual(self.locate("remove this", "deleted"), (0, "line 2\n"))

    def test_require_a_single_matching_line(self):
        for quote in ("same", "unknown", "private text\nsame"):
            with self.subTest(quote=quote):
                self.assertEqual(self.locate(quote), (1, ""))
        self.assertEqual(self.locate("private text"), (0, "line 2\n"))

    def test_reject_blank_quotes_even_with_one_line(self):
        self.head = self.commit("one line", "only  line\n")
        for quote in ("", "  "):
            with self.subTest(quote=quote):
                self.assertEqual(self.locate(quote), (1, ""))

    def test_reject_an_unknown_side(self):
        self.assertEqual(self.locate("private text", "other"), (1, ""))

    def test_never_identify_a_link_as_a_source_file(self):
        (self.repository / "link").symlink_to(self.file)
        self.run_git("add", "link")
        self.head = self.commit("add link", "only line\n")
        self.assertEqual(self.locate(self.file, file="link"), (1, ""))

    def test_require_an_exact_repository_path(self):
        for path in ("missing", "./rule [1].md"):
            with self.subTest(path=path):
                self.assertNotEqual(self.locate("private text", file=path)[0], 0)

    def test_ignore_local_replacements(self):
        self.run_git("replace", self.head, self.base)
        self.assertEqual(self.locate("private text"), (0, "line 2\n"))

    def test_require_the_full_base_id(self):
        self.assertNotEqual(self.locate("private text", base="")[0], 0)
        self.assertEqual(
            self.locate("remove this", "deleted", base=self.base[:12]), (1, "")
        )

    def test_stop_if_head_changed(self):
        self.assertEqual(self.locate("remove this", head=self.base), (1, ""))

    def test_check_files_up_to_one_mibibyte(self):
        prefix = "match\n"
        limit = 1024 * 1024
        for size, expected in ((limit, (0, "line 1\n")), (limit + 1, (1, ""))):
            with self.subTest(size=size):
                self.head = self.commit(str(size), prefix + "x" * (size - len(prefix)))
                self.assertEqual(self.locate("match"), expected)


class ReviewHistoryTest(ReviewRepository):
    """Run the preparation example only. Never start a review client."""

    def setUp(self):
        super().setUp()
        skill = probe.ROOT / "template/.agents/skills/review-change/SKILL.md"
        self.prepare = skill.read_text().split("```sh\n", 1)[1].split("\n```", 1)[0]
        for tool in ("git", "mktemp"):
            (self.root / tool).symlink_to(shutil.which(tool))
        self.start = self.commit("old")

    def commit(self, rule, *parents):
        (self.repository / "rule").write_text(rule + "\n")
        (self.repository / "count").write_text(str(len(parents)) + "\n")
        self.run_git("add", "rule", "count")
        tree = self.run_git("write-tree")
        flags = [part for parent in parents for part in ("-p", parent)]
        return self.run_git(
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
            "commit-tree",
            tree,
            "-m",
            rule,
            *flags,
        )

    def prepare_diff(self, base, head):
        self.run_git("update-ref", "HEAD", head)
        return subprocess.run(
            ["/bin/sh", "-c", self.prepare],
            check=False,
            stdin=subprocess.DEVNULL,
            cwd=self.repository,
            env={
                "PATH": str(self.root),
                "HOME": str(self.root),
                "TMPDIR": str(self.root),
                "LC_ALL": "C",
                "base": base,
                "head": head,
            },
            capture_output=True,
            text=True,
            timeout=10,
        )

    def read_diff(self, base, head):
        result = self.prepare_diff(base, head)
        self.assertEqual(result.returncode, 0, result.stderr)
        return (Path(result.stdout.strip()) / "pr.diff").read_text()

    def test_two_merge_bases_cannot_select_one_side_of_the_review(self):
        left = self.commit("left", self.start)
        right = self.commit("right", self.start)
        base = self.commit("base", left, right)
        head = self.commit("head", right, left)
        bases = self.run_git("merge-base", "--all", base, head).splitlines()
        self.assertCountEqual(bases, [left, right])
        result = self.prepare_diff(base, head)
        self.assertNotEqual(result.returncode, 0)
        self.assertEqual(result.stdout, "")
        self.assertIn("multiple merge bases", result.stderr)

    def test_shallow_history_can_hide_a_reverted_rule(self):
        # Leave history beyond both depths so the retry is still shallow.
        fork = self.start
        for rule in ("one", "two", "three", "old"):
            fork = self.commit(rule, fork)
        base = self.commit("required", fork)
        first = self.commit("first", base)
        second = self.commit("second", first)
        side = self.commit("side", fork)
        head = self.commit("old", second, side)
        self.assertEqual(self.run_git("merge-base", "--all", base, head), base)
        self.run_git("update-ref", "refs/heads/main", head)
        self.run_git("update-ref", "refs/heads/base", base)
        shallow = self.root / "copy"
        self.run_git(
            "clone",
            "--quiet",
            "--depth=3",
            "--no-single-branch",
            self.repository.as_uri(),
            str(shallow),
        )
        self.repository = shallow
        self.assertEqual(self.run_git("merge-base", "--all", base, head), fork)
        self.assertEqual(
            self.run_git("diff", "--name-only", f"{base}...{head}"), "count"
        )
        result = self.prepare_diff(base, head)
        self.assertEqual(result.returncode, 1)
        self.assertEqual(result.stdout, "")
        self.assertIn("`git merge-base --is-ancestor` returned 1\n", result.stderr)
        self.assertIn("help: fetch more history and verify both commits", result.stderr)

        self.run_git("fetch", "--quiet", "--deepen=1", "origin")
        self.assertEqual(self.run_git("rev-parse", "--is-shallow-repository"), "true")
        self.assertEqual(self.run_git("merge-base", "--all", base, head), base)
        diff = self.read_diff(base, head)
        self.assertIn("-required\n+old\n", diff)
        self.assertIn("-1\n+2\n", diff)

    def assert_head_changes(self, diff):
        self.assertIn("diff --git a/count b/count\n", diff)
        self.assertIn("-0\n+1\n", diff)
        self.assertIn("diff --git a/rule b/rule\n", diff)
        self.assertIn("-old\n+new\n", diff)
        self.assertNotIn("other", diff)

    def test_diverged_branches_show_only_the_head_change(self):
        base = self.commit("other", self.start)
        head = self.commit("new", self.start)
        diff = self.read_diff(base, head)
        self.assert_head_changes(diff)

        # A local graft makes the other branch appear to be the parent.
        grafts = self.repository / ".git/info/grafts"
        grafts.parent.mkdir(exist_ok=True)
        grafts.write_text(f"{head} {base}\n")
        repeated = self.read_diff(base, head)
        self.assert_head_changes(repeated)
        self.assertEqual(repeated, diff)
        self.assertEqual(grafts.read_text(), f"{head} {base}\n")

    def test_local_replacement_cannot_change_the_reviewed_commit(self):
        head = self.commit("published", self.start)
        local = self.commit("local", self.start)
        self.run_git("replace", head, local)
        self.assertIn("+local", self.run_git("diff", f"{self.start}...{head}"))
        diff = self.read_diff(self.start, head)
        self.assertIn("-old\n+published\n", diff)
        self.assertNotIn("+local", diff)
        self.assertEqual(self.run_git("replace", "--list"), head)
