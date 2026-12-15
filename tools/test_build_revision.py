"""Check the real Cargo revision stamp across incremental builds."""

import json
import os
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

RUNNER = Path(__file__).resolve().parents[1] / "runner"
MAX_OUTPUT = 1024 * 1024
COMMAND_SECONDS = 30


class BuildRevision(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.crate = self.root / "runner"
        for name in ("build.rs", "src/child.rs", "src/output/stdout.rs"):
            (self.crate / name).parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(RUNNER / name, self.crate / name)
        (self.crate / "Cargo.toml").write_text(
            '[package]\nname="trial"\nversion="1.0.0"\nedition="2024"\n'
        )
        (self.crate / "src/main.rs").write_text(
            'fn main(){println!("{}",env!("HARNESS_BUILD_REVISION"));}\n'
        )
        self.env = dict(os.environ, GIT_CONFIG_GLOBAL=os.devnull, GIT_CONFIG_NOSYSTEM="1",
                        CARGO_TARGET_DIR=str(self.root / "target"),
                        CARGO_BUILD_BUILD_DIR=str(self.root / "build"))
        for key in ("GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE", "GIT_COMMON_DIR"):
            self.env.pop(key, None)
        self.command("git", "init", "-q", "--template=", "-b", "main", "..")
        self.command("git", "add", "src", "build.rs", "Cargo.toml")

    def command(self, *args):
        # A regular file also works on hosts where selectors cannot read pipes.
        with tempfile.TemporaryFile() as output:
            subprocess.run(args, cwd=self.crate, env=self.env, stdout=output,
                           timeout=COMMAND_SECONDS, check=True)
            output.seek(0)
            data = output.read(MAX_OUTPUT + 1)
        self.assertLessEqual(len(data), MAX_OUTPUT)
        return data.decode().strip()

    def stamp(self):
        return self.command("cargo", "run", "--offline", "--quiet")

    def check_reuse(self):
        events = self.command("cargo", "build", "--offline", "--message-format=json")
        builds = (json.loads(line) for line in events.splitlines())
        binaries = [
            row["fresh"] for row in builds
            if row["reason"] == "compiler-artifact" and row["target"]["kind"] == ["bin"]
        ]
        self.assertEqual(binaries, [True])

    def commit(self):
        self.command("git", "-c", "user.email=trial@example.test", "-c", "user.name=trial",
                     "commit", "--allow-empty", "-qm", "trial")
        return self.command("git", "rev-parse", "HEAD")

    def test_loose_packed_detached_and_archived(self):
        for _ in range(2):
            head = self.commit()
            self.assertEqual(self.stamp(), head)
        self.command("git", "pack-refs", "--all")
        self.assertEqual(self.stamp(), self.command("git", "rev-parse", "HEAD"))
        head = self.commit()
        self.assertEqual(self.stamp(), head)
        self.command("git", "switch", "-q", "--detach", "HEAD~1")
        self.assertEqual(self.stamp(), self.command("git", "rev-parse", "HEAD"))
        self.check_reuse()
        (self.root / ".git").rename(self.root / "metadata")
        self.assertEqual(self.stamp(), "unknown")
        self.check_reuse()

    def check_recovery(self):
        broken = self.root / "broken.config"
        broken.write_text("[incomplete")
        head = self.commit()
        self.env["GIT_CONFIG_GLOBAL"] = str(broken)
        self.assertEqual(self.stamp(), "unknown")
        self.env["GIT_CONFIG_GLOBAL"] = os.devnull
        self.assertEqual(self.stamp(), head)
        self.check_reuse()

    def test_recover_after_a_git_failure(self):
        self.check_recovery()
        self.check_recovery()

    def test_retry_cannot_collide_with_a_git_file(self):
        (self.root / ".git/harness-retry-revision").touch()
        self.check_recovery()

    def test_branch_query_failure_cannot_freeze_a_known_commit(self):
        head = self.commit()
        # Run real Git except when the build script asks for the branch name.
        source = self.root / "probe.rs"
        source.write_text("""use std::{env, process::{Command, exit}};
fn main() {
    let args: Vec<_> = env::args_os().skip(1).collect();
    if args.iter().any(|arg| arg == "symbolic-ref" || arg == "--symbolic-full-name") {
        std::fs::write("branch-probe", "failed").unwrap();
        exit(42);
    }
    let status = Command::new(env::var_os("REAL_GIT").unwrap()).args(args).status().unwrap();
    exit(status.code().unwrap_or(1));
}
""")
        wrapper = self.root / ("git.exe" if os.name == "nt" else "git")
        self.command("rustc", str(source), "-o", str(wrapper))
        path = self.env["PATH"]
        self.env["REAL_GIT"] = shutil.which("git", path=path)
        self.env["PATH"] = str(self.root) + os.pathsep + path
        self.assertEqual(self.stamp(), head)
        self.assertEqual((self.crate / "branch-probe").read_text(), "failed")
        self.env["PATH"] = path
        next_head = self.commit()
        self.assertNotEqual(head, next_head)
        self.assertEqual(self.stamp(), next_head)
        self.check_reuse()
