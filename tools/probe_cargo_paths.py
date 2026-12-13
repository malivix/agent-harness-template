"""Check Cargo recovery and two local packages outside a workspace.

Run python3 -B tools/probe_cargo_paths.py after building the runner.
The test uses temporary folders, the local toolchain and no network.
"""

import os
import re
import subprocess
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory
from typing import NamedTuple

if __package__:
    from .probe_cargo_scope import Mode, Runner, setup
    from .probe_local_checks import HARNESS, install
else:
    from probe_cargo_scope import Mode, Runner, setup
    from probe_local_checks import HARNESS, install

DIRECT = ("cargo", "test", "--offline", "--locked", "--manifest-path")
PACKAGE = '[package]\nname = "{}"\nversion = "0.1.0"\nedition = "2021"\n'
SUPPORT = """pub fn value() -> i32 { 42 }
pub fn ready() -> bool { true }
#[test] fn check_support() { assert!(value() > 0); }
"""
MIDDLE = """pub use support::value;
#[test] fn check_middle() { assert!(support::ready()); }
"""
CONSUMER = """#[test] fn check_consumer() { assert_eq!(middle::value(), 42); }
"""


def prepare(root, env):
    setup(root, env)
    manifest = root / "Cargo.toml"
    workspace = manifest.read_text().partition("[package]")[0]
    manifest.write_text(
        workspace.replace(
            "[workspace]\n", '[workspace]\nexclude = ["support", "middle"]\n'
        )
    )
    for name, source in (("support", SUPPORT), ("middle", MIDDLE)):
        folder = root / name
        (folder / "src").mkdir(parents=True)
        (folder / "src/lib.rs").write_text(source)
        (folder / "Cargo.toml").write_text(PACKAGE.format(name))
    consumer = root / "crates/consumer"
    (consumer / "src/lib.rs").write_text(CONSUMER)
    for folder, dep, path in (
        (root / "middle", "support", "../support"),
        (consumer, "middle", "../../middle"),
    ):
        with (folder / "Cargo.toml").open("a") as file:
            file.write(f'[dependencies]\n{dep} = {{ path = "{path}" }}\n')
    for folder in (root, root / "support", root / "middle"):
        subprocess.run(
            ["cargo", "generate-lockfile", "--offline"],
            cwd=folder,
            env=env,
            check=True,
            timeout=30,
            stdout=subprocess.DEVNULL,
        )


class CargoCall(NamedTuple):
    scratch: Path
    temporary: Path
    temporary_alias: Path
    target: Path
    build: Path
    warnings: str
    command: list[str]


class CargoRecovery(unittest.TestCase):
    """Run the installed shell example with local tools that record their inputs."""

    def setUp(self):
        work = TemporaryDirectory(prefix="cargo trial ")
        self.addCleanup(work.cleanup)
        self.root = Path(work.name).resolve()
        install(self.root, "core")
        skill = self.root / ".agents/skills/ship-a-change/SKILL.md"
        section = skill.read_text().split("## Check restored Cargo inputs\n")[1]
        self.section = section.partition("\n## ")[0]
        self.command = self.section.split("```sh\n")[1].split("\n```")[0]
        self.unit = self.root
        self.tools = self.root / "tools"
        self.tools.mkdir()
        for name in ("cargo-nextest", "cargo"):
            tool = self.tools / name
            tool.write_text(
                """#!/bin/sh
set -eu
printf '%s\\n' "$1" >> calls
printf '%s\\n' "$TMPDIR" "$TEMP" "$TMP" "$CARGO_TARGET_DIR" "$CARGO_BUILD_BUILD_DIR" \\
  "${CARGO_BUILD_WARNINGS-}" "$@" > "$1.args"
test ! -e "$TMPDIR/sample-output" || exit 73
mkdir "$TMPDIR/sample-output"
if test "$1" = "$fail"; then exit 42; fi
if test "$1" = nextest && test "$3" = --config-file; then
  cat "$4" > selected.toml
fi
"""
            )
            tool.chmod(0o700)

    def read_call(self, name):
        record = (self.unit / f"{name}.args").read_text().splitlines()
        return CargoCall(*map(Path, record[:5]), record[5], record[6:])

    def invoke(
        self, *, fail="", targets="with-lib", expected=0, temporary_parent=None, config=""
    ):
        result = subprocess.run(
            ["sh", "-c", self.command],
            cwd=self.unit,
            env={
                "PATH": f"{self.tools}:{os.defpath}",
                "HOME": str(self.root),
                "TMPDIR": temporary_parent or str(self.root),
                "TEMP": str(self.root),
                "TMP": str(self.root),
                "tools": str(self.tools),
                "targets": targets,
                **({"nextest_config": config} if config else {}),
                "fail": fail,
            },
            capture_output=True,
            text=True,
            timeout=10,
            check=False,
        )
        self.assertEqual(result.returncode, expected, result.stderr)
        calls = self.unit / "calls"
        return calls.read_text().splitlines() if calls.exists() else []

    def test_isolate_temporary_inputs_between_runs_and_steps(self):
        marker = self.root / "sample-output"
        marker.write_text("other run")
        names = ["nextest", "test", "clippy"]
        seen = set()
        for attempt in (1, 2):
            self.assertEqual(self.invoke(), names * attempt)
            builds = set()
            for name in names:
                call = self.read_call(name)
                scratch, target, build = call.scratch, call.target, call.build
                self.assertEqual((call.temporary, call.temporary_alias), (scratch, scratch))
                self.assertTrue((scratch / "sample-output").is_dir())
                self.assertEqual(scratch.parent, target.parent)
                self.assertEqual(scratch.parent, build.parent)
                self.assertEqual(scratch.parent.parent, self.root)
                self.assertEqual(len({target, build, scratch}), 3)
                self.assertNotIn(scratch, seen)
                seen.add(scratch)
                builds.add((target, build))
            self.assertEqual(len(builds), 1)
            self.assertEqual(len({folder.parent for folder in seen}), attempt)
            self.assertEqual(marker.read_text(), "other run")

    def test_require_absolute_temporary_paths_for_package_subfolders(self):
        self.invoke(temporary_parent=".")
        call = self.read_call("nextest")
        for folder in (call.scratch, call.temporary, call.temporary_alias, call.target, call.build):
            self.assertTrue(folder.is_absolute(), folder)

    def test_keep_the_pinned_commands_and_warning_policy(self):
        self.assertEqual(self.invoke(), ["nextest", "test", "clippy"])
        for name, warnings, command in (
            ("nextest", "", "nextest run --locked --profile default --retries 0 --no-tests=fail --workspace"),
            ("test", "", "test --locked --workspace --doc"),
            ("clippy", "deny", "clippy --locked --workspace --all-targets"),
        ):
            call = self.read_call(name)
            self.assertEqual(call.warnings, warnings)
            self.assertEqual(call.command, command.split())

    def test_locate_the_report_from_the_unit_directory(self):
        setup = " ".join(self.section.partition("```sh")[0].split())
        self.assertIn(
            "For each affected Rust unit, find its fast nextest step in `harness/gates.toml`. "
            "From the project root, enter the step's `dir` if specified. "
            "If it uses `--config-file`, set `nextest_config` to that path. "
            "Otherwise, run `unset nextest_config`.",
            setup,
        )
        self.assertIn(
            "`target/nextest/default/junit.xml` relative to the unit root",
            self.section.partition("\n```\n")[2],
        )

    def test_pass_the_unit_config_only_to_nextest(self):
        self.unit = self.root / "apps/shop"
        self.unit.mkdir(parents=True)
        settings = self.root / "shared settings/nextest.toml"
        settings.parent.mkdir()
        settings.write_text('[profile.default.junit]\npath = "junit.xml"\n')
        config = "../../shared settings/nextest.toml"
        self.assertEqual(self.invoke(config=config), ["nextest", "test", "clippy"])
        self.assertEqual(
            self.read_call("nextest").command,
            ["nextest", "run", "--config-file", config]
            + "--locked --profile default --retries 0 --no-tests=fail --workspace".split(),
        )
        self.assertEqual((self.unit / "selected.toml").read_bytes(), settings.read_bytes())
        for name in ("test", "clippy"):
            self.assertNotIn("--config-file", self.read_call(name).command)

    def test_binary_only_skips_documentation_tests(self):
        self.assertEqual(self.invoke(targets="no-lib"), ["nextest", "clippy"])

    def test_stop_at_the_first_failed_command(self):
        sequence = ["nextest", "test", "clippy"]
        for index, name in enumerate(sequence, 1):
            with self.subTest(fail=name):
                self.assertEqual(self.invoke(fail=name, expected=42), sequence[:index])
                (self.root / "calls").unlink()


class CargoPaths(unittest.TestCase):
    def test_installed_instructions(self):
        with TemporaryDirectory() as work:
            root = Path(work)
            install(root, "core")
            text = (root / ".agents/skills/ship-a-change/SKILL.md").read_text()
        text = text.partition("## Check and deliver")[2].partition(
            "## Check restored Cargo inputs"
        )[0]
        for phrase in (
            "If checkouts share a target or build folder, [check the build](#check-restored-cargo-inputs)",
            "path dependency",
            "outside the workspace",
            "indirect",
            "including intermediate packages",
            "affected tests ran and passed in each package",
            "Repeat all affected checks after repair",
            "fresh target and build folders for each affected nonmember",
            "CARGO_TARGET_DIR",
            "CARGO_BUILD_BUILD_DIR",
            "harness verify fast --all-units",
            " ".join((*DIRECT, '"$manifest"')),
        ):
            with self.subTest(phrase=phrase):
                self.assertIn(phrase, text)

        self.assertIn(
            "After restores, link changes or shared builds, "
            "use fresh target and build folders for each affected nonmember.",
            " ".join(text.split()),
        )

    @staticmethod
    def cargo_environment(home):
        env = {
            "PATH": os.environ["PATH"],
            "HOME": str(home),
            "CARGO_HOME": str(home / "cargo"),
            "RUSTUP_HOME": os.environ.get(
                "RUSTUP_HOME", str(Path.home() / ".rustup")
            ),
            "CARGO_NET_OFFLINE": "true",
            "GIT_CEILING_DIRECTORIES": str(home),
            "GIT_CONFIG_NOSYSTEM": "1",
        }
        if "RUSTUP_TOOLCHAIN" in os.environ:
            env["RUSTUP_TOOLCHAIN"] = os.environ["RUSTUP_TOOLCHAIN"]
        return env

    def test_restored_edit_with_separate_build_folder(self):
        with TemporaryDirectory() as work:
            home = Path(work).resolve()
            root = home / "app"
            env = self.cargo_environment(home)
            setup(root, env)
            (root / ".cargo").mkdir()
            (root / ".cargo/config.toml").write_text(
                '[build]\nbuild-dir = "../intermediate"\n'
            )
            code, log, _ = Runner(HARNESS, root, env).verify(Mode.WIDE)
            self.assertEqual(code, 0, log)
            self.assertIn("check_consumer ... ok", log)
            self.assertTrue((home / "intermediate").is_dir())
            source = root / "crates/consumer/src/lib.rs"
            stamp = source.stat()
            original = source.read_bytes()
            fault = original.replace(b'"ok"', b'"no"')
            self.assertNotEqual(original, fault)
            for label, data, expected in (("edit", fault, 1), ("repair", original, 0)):
                source.write_bytes(data)
                os.utime(source, ns=(stamp.st_atime_ns, stamp.st_mtime_ns))
                build = home / label / "build"
                fresh = dict(
                    env,
                    CARGO_TARGET_DIR=str(home / label / "target"),
                    CARGO_BUILD_BUILD_DIR=str(build),
                )
                code, log, _ = Runner(HARNESS, root, fresh).verify(Mode.WIDE)
                self.assertEqual(code, expected, log)
                self.assertTrue(build.is_dir())
                self.assertIn("check_shell ... ok", log)
                if expected:
                    self.assertIn("check_consumer ... FAILED", log)
                    self.assertIn("shared data changed", log)
                else:
                    self.assertIn("check_consumer ... ok", log)

    def test_one_file_can_require_three_runs(self):
        with TemporaryDirectory() as work:
            home = Path(work).resolve()
            root = home / "app"
            env = self.cargo_environment(home)
            prepare(root, env)
            runner = Runner(HARNESS, root, env)
            source = root / "support/src/lib.rs"
            self.check_runs(runner)
            for original, fault, failed in (
                ("{ 42 }", "{ 41 }", {"consumer"}),
                ("{ true }", "{ false }", {"middle"}),
                ("value() > 0", "value() < 0", {"support"}),
            ):
                source.write_text(SUPPORT.replace(original, fault))
                if failed == {"support"}:
                    os.utime(source, (946684800, 946684800))
                self.check_runs(runner, failed, fresh=failed == {"support"})
            source.write_text(SUPPORT)
            self.check_runs(runner, fresh=True)

    def check_runs(self, runner, failed=(), *, fresh=False):
        code, log, _ = runner.verify(Mode.WIDE)
        self.assertEqual(code, int("consumer" in failed))
        self.check_test(log, "consumer", failed)
        for name in ("middle", "support"):
            cache = runner.root.parent / name
            if fresh:
                temporary = TemporaryDirectory(dir=runner.root.parent)
                self.addCleanup(temporary.cleanup)
                cache = Path(temporary.name)
            result = subprocess.run(
                [*DIRECT, f"{name}/Cargo.toml"],
                cwd=runner.root,
                env=dict(
                    runner.environment,
                    CARGO_TARGET_DIR=str(cache / "target"),
                    CARGO_BUILD_BUILD_DIR=str(cache / "build"),
                ),
                timeout=30,
                check=False,
                capture_output=True,
                text=True,
            )
            self.assertEqual(
                result.returncode, 101 if name in failed else 0, result.stderr
            )
            self.check_test(result.stdout, name, failed)

    def test_rejects_unrelated_panics_in_the_expected_test(self):
        for name, cause in (
            ("consumer", "assertion `left == right` failed\n  left: 0\n right: 3"),
            ("consumer", "another panic"),
            ("middle", "assertion failed: false"),
            ("support", "assertion failed: true"),
        ):
            log = f"test check_{name} ... FAILED\n{cause}\n"
            with (
                self.subTest(name=name, cause=cause),
                self.assertRaises(AssertionError),
            ):
                self.check_test(log, name, {name})

    def check_test(self, output, name, failed):
        observed = re.findall(r"^test (\w+) \.\.\. (\w+)$", output, re.MULTILINE)
        self.assertEqual(
            observed, [(f"check_{name}", "FAILED" if name in failed else "ok")]
        )
        if name in failed:
            expected = {
                "consumer": "assertion `left == right` failed\n  left: 41\n right: 42",
                "middle": "assertion failed: support::ready()",
                "support": "assertion failed: value() < 0",
            }
            self.assertIn("\n" + expected[name] + "\n", output)


if __name__ == "__main__":
    unittest.main()
