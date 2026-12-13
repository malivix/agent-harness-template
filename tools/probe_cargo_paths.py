"""Check the delivery procedure with two local packages outside a Cargo workspace.

Run python3 -B tools/probe_cargo_paths.py after building the runner.
The test uses temporary folders, the local toolchain and no network.
"""

import os
import re
import subprocess
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory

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
            "path dependency",
            "outside the workspace",
            "indirect",
            "harness verify fast --all-units",
            " ".join((*DIRECT, '"$manifest"')),
        ):
            with self.subTest(phrase=phrase):
                self.assertIn(phrase, text)

    def test_one_file_can_require_three_runs(self):
        with TemporaryDirectory() as work:
            home = Path(work).resolve()
            root = home / "app"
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
                self.check_runs(runner, failed)
            source.write_text(SUPPORT)
            self.check_runs(runner)

    def check_runs(self, runner, failed=()):
        code, log, _ = runner.verify(Mode.WIDE)
        self.assertEqual(code, int("consumer" in failed))
        self.check_test(log, "consumer", failed)
        for name in ("middle", "support"):
            result = subprocess.run(
                [*DIRECT, f"{name}/Cargo.toml"],
                cwd=runner.root,
                env=dict(
                    runner.environment, CARGO_TARGET_DIR=str(runner.root.parent / name)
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

    def check_test(self, output, name, failed):
        observed = re.findall(r"^test (\w+) \.\.\. (\w+)$", output, re.MULTILINE)
        self.assertEqual(
            observed, [(f"check_{name}", "FAILED" if name in failed else "ok")]
        )


if __name__ == "__main__":
    unittest.main()
