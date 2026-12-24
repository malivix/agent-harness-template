"""Run the release planner from an adopter checkout without network access."""

import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

import tomllib

TOOLS = Path(__file__).resolve().parent
CATALOG = tomllib.loads((TOOLS / "ci_releases.toml").read_text())
DOWNLOAD = (
    """'python3 -I -B "$RUNNER_TEMP/harness-runner/tools/ci_releases.py" --download'"""
)
RUNNER = subprocess.check_output(
    ["git", "rev-parse", "HEAD"], cwd=TOOLS, text=True, timeout=10
).strip()


class Plan(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.patch = self.root / "plan.patch"
        harness = self.root / "harness"
        harness.mkdir()
        self.project = harness / "project.toml"
        self.project.write_text(f"""[project]
runner = "harness"
[harness]
crate_dir = ""
template_repo = "https://example.test/team/template.git"
runner_rev = "{RUNNER}"
[ci]
setup = ["prepare project", "check local"] # keep this
""")
        self.tools = harness / "tools.toml"
        self.tools.write_text(
            "".join(
                f'[tool.{name}]\nversion = "{item["version"]}"\nsource = "{item["source"]}"\n'
                + (
                    'version_args = ["llvm-cov", "--version"]\n'
                    if name == "cargo-llvm-cov"
                    else ""
                )
                for name, item in CATALOG.items()
            )
        )

    def plan(self, arch, code=0, tools=TOOLS):
        before = self.project.read_bytes(), self.tools.read_bytes()
        result = subprocess.run(
            [
                sys.executable,
                "-I",
                "-B",
                tools / "plan_ci_releases.py",
                arch,
                self.patch,
            ],
            cwd=self.root,
            capture_output=True,
            check=False,
            timeout=10,
            text=True,
        )
        self.assertEqual(result.returncode, code, result.stderr)
        self.assertEqual(before, (self.project.read_bytes(), self.tools.read_bytes()))
        self.assertNotIn("prepare project", result.stdout + result.stderr)
        return result

    def apply(self):
        subprocess.run(
            ["git", "apply", self.patch], cwd=self.root, check=True, timeout=10
        )
        self.patch.unlink()

    def test_patch_preserves_setup_and_adds_only_target_binary_hashes(self):
        self.plan("x86_64")
        self.apply()
        self.assertIn("# keep this", self.project.read_text())
        config = tomllib.loads(self.project.read_text())
        self.assertEqual(config["harness"]["runner_rev"], RUNNER)
        self.assertEqual(
            config["ci"]["setup"],
            [
                'python3 -I -B "$RUNNER_TEMP/harness-runner/tools/ci_releases.py" --download',
                "prepare project",
                "check local",
            ],
        )
        for name, row in tomllib.loads(self.tools.read_text())["tool"].items():
            self.assertEqual(row["sha256"], CATALOG[name]["x86_64"]["binary"])
        self.plan("x86_64")
        self.assertFalse(self.patch.exists())

    def test_a_new_project_leaves_out_the_default_runner(self):
        text = self.project.read_text().replace('runner = "harness"\n', "")
        self.project.write_text(text)
        self.plan("x86_64")
        self.apply()
        self.assertIn("ci_releases.py", self.project.read_text())

    def test_restore_after_worker_setup_keeps_its_position(self):
        text = self.project.read_text().replace(
            '"check local"', DOWNLOAD + ', "check local"'
        )
        self.project.write_text(text)
        self.plan("x86_64")
        self.apply()
        self.assertEqual(self.project.read_text(), text)
        self.plan("x86_64")
        self.assertFalse(self.patch.exists())

    def test_duplicate_download_after_worker_setup_stops_the_plan(self):
        text = self.project.read_text().replace(
            '"check local"', f"{DOWNLOAD}, {DOWNLOAD}"
        )
        self.project.write_text(text)
        self.assertIn("release-setup:", self.plan("x86_64", 1).stderr)
        self.assertFalse(self.patch.exists())

    def test_existing_restore_never_competes_with_a_second_installer(self):
        for line in [
            "python3 ci_tools.py --expect pin",
            "python3 ci_releases.py --archives /local",
        ]:
            with self.subTest(line=line):
                text = self.project.read_text()
                self.project.write_text(text.replace("check local", line))
                self.assertIn("release-setup:", self.plan("aarch64", 1).stderr)
                self.assertFalse(self.patch.exists())
                self.project.write_text(text)

    def test_wrong_revision_and_custom_install_stop_before_output(self):
        text = self.project.read_text()
        for bad in [
            text.replace(RUNNER, "a" * 40),
            text.replace("[ci]", '[ci]\ninstall_harness = "custom"'),
        ]:
            with self.subTest():
                self.project.write_text(bad)
                self.assertIn("release-runner:", self.plan("x86_64", 1).stderr)
                self.assertFalse(self.patch.exists())

    def test_arm_preserves_other_sources_versions_and_existing_digests(self):
        text = self.tools.read_text()
        text = text.replace(
            CATALOG["cargo-deny"]["source"], "https://example.test/other"
        )
        text = text.replace(CATALOG["cargo-nextest"]["version"], "1.0.0")
        text = text.replace(
            "[tool.lychee]", '[tool.lychee]\nsha256 = "' + "a" * 64 + '"'
        )
        self.tools.write_text(text)
        self.plan("aarch64")
        self.apply()
        expected = tomllib.loads(text)
        expected["tool"]["cargo-llvm-cov"]["sha256"] = CATALOG["cargo-llvm-cov"][
            "aarch64"
        ]["binary"]
        self.assertEqual(tomllib.loads(self.tools.read_text()), expected)

    def test_a_fake_header_in_a_comment_cannot_hide_a_missing_edit(self):
        self.tools.write_text("# [tool.cargo-deny]\n" + self.tools.read_text())
        self.plan("aarch64", 1)
        self.assertFalse(self.patch.exists())

    def test_output_must_be_new(self):
        self.patch.write_text("existing")
        self.plan("aarch64", 1)
        self.assertEqual(self.patch.read_text(), "existing")

    def test_limit_also_applies_after_hashes_are_added(self):
        self.tools.write_bytes(
            self.tools.read_bytes()
            + b"#"
            + b"x" * (1024 * 1024 - self.tools.stat().st_size - 10)
            + b"\n"
        )
        self.plan("x86_64", 1)
        self.assertFalse(self.patch.exists())

    def test_preserves_crlf_and_one_line_empty_setup(self):
        self.project.write_bytes(
            self.project.read_bytes()
            .replace(b'["prepare project", "check local"]', b"[]")
            .replace(b"\n", b"\r\n")
        )
        self.tools.write_bytes(self.tools.read_bytes().replace(b"\n", b"\r\n"))
        self.plan("aarch64")
        self.apply()
        for path in [self.project, self.tools]:
            self.assertNotIn(b"\n", path.read_bytes().replace(b"\r\n", b""))

    def test_bad_tool_table_reports_the_problem_without_a_traceback(self):
        self.tools.write_text('tool = "bad"\n')
        message = self.plan("x86_64", 1).stderr
        self.assertIn("release-plan:", message)
        self.assertNotIn("Traceback", message)
        self.assertFalse(self.patch.exists())

    def test_copy_inside_another_repo_cannot_use_its_parent_revision(self):
        subprocess.run(["git", "init", "-q"], cwd=self.root, timeout=10, check=True)
        subprocess.run(
            [
                "git",
                "-c",
                "user.name=Trial",
                "-c",
                "user.email=trial@example.test",
                "-c",
                "commit.gpgsign=false",
                "-c",
                "core.hooksPath=/dev/null",
                "commit",
                "-qm",
                "trial",
                "--allow-empty",
            ],
            cwd=self.root,
            timeout=10,
            check=True,
        )
        parent = subprocess.check_output(
            ["git", "rev-parse", "HEAD"], cwd=self.root, text=True, timeout=10
        ).strip()
        self.project.write_text(self.project.read_text().replace(RUNNER, parent))
        copy = self.root / "copy" / "tools"
        copy.mkdir(parents=True)
        for name in (
            "plan_ci_releases.py",
            "ci_tools.py",
            "ci_releases.py",
            "bounded_output.py",
            "ci_releases.toml",
        ):
            shutil.copyfile(TOOLS / name, copy / name)
        self.assertIn("release-runner:", self.plan("x86_64", 1, copy).stderr)
        self.assertFalse(self.patch.exists())
