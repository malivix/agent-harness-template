"""Check the real Cargo revision stamp across incremental builds."""

import json
import os
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

RUNNER = Path(__file__).resolve().parents[1] / "runner"


class BuildRevision(unittest.TestCase):
    def test_loose_packed_detached_and_archived(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            crate = root / "runner"
            for name in ("build.rs", "src/child.rs", "src/output/stdout.rs"):
                (crate / name).parent.mkdir(parents=True, exist_ok=True)
                shutil.copyfile(RUNNER / name, crate / name)
            (crate / "Cargo.toml").write_text(
                '[package]\nname="trial"\nversion="1.0.0"\nedition="2024"\n'
            )
            (crate / "src/main.rs").write_text(
                'fn main(){println!("{}",env!("HARNESS_BUILD_REVISION"));}\n'
            )
            env = dict(os.environ, GIT_CONFIG_GLOBAL=os.devnull, GIT_CONFIG_NOSYSTEM="1",
                       CARGO_TARGET_DIR=str(root / "target"), CARGO_BUILD_BUILD_DIR=str(root / "build"))
            for key in ("GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE", "GIT_COMMON_DIR"):
                env.pop(key, None)

            def run(*args):
                return subprocess.check_output(
                    args, cwd=crate, env=env, text=True, timeout=30
                ).strip()

            def stamp():
                return run("cargo", "run", "--offline", "--quiet")

            def check_reuse():
                events = run("cargo", "build", "--offline", "--message-format=json")
                builds = (json.loads(line) for line in events.splitlines())
                binaries = [
                    row["fresh"] for row in builds
                    if row["reason"] == "compiler-artifact" and row["target"]["kind"] == ["bin"]
                ]
                self.assertEqual(binaries, [True])

            def commit():
                run("git", "-c", "user.email=trial@example.test", "-c", "user.name=trial",
                    "commit", "--allow-empty", "-qm", "trial")
                return run("git", "rev-parse", "HEAD")

            run("git", "init", "-q", "--template=", "-b", "main", "..")
            run("git", "add", "src", "build.rs", "Cargo.toml")
            broken = root / "broken.config"
            broken.write_text("[incomplete")
            for _ in range(2):
                head = commit()
                env["GIT_CONFIG_GLOBAL"] = str(broken)
                self.assertEqual(stamp(), "unknown")
                env["GIT_CONFIG_GLOBAL"] = os.devnull
                self.assertEqual(stamp(), head)
                check_reuse()
            for _ in range(2):
                head = commit()
                self.assertEqual(stamp(), head)
            run("git", "pack-refs", "--all")
            self.assertEqual(stamp(), run("git", "rev-parse", "HEAD"))
            head = commit()
            self.assertEqual(stamp(), head)
            run("git", "switch", "-q", "--detach", "HEAD~1")
            self.assertEqual(stamp(), run("git", "rev-parse", "HEAD"))
            (root / ".git").rename(root / "metadata")
            self.assertEqual(stamp(), "unknown")
            check_reuse()
