"""Check whether overlapping test processes keep their own Git fixtures.

Run python3 -B tools/probe_fixtures.py with rustc and Git on PATH.
Exit 0 means isolated, 1 means lost content and 2 means invalid evidence.
The compiled driver and its Git repositories live in a temporary directory.
"""

import os
import subprocess
import sys
from pathlib import Path
from tempfile import TemporaryDirectory

SOURCE = Path(__file__).resolve().parents[1] / "runner/src/fixture.rs"
DRIVER = """
mod fixture;

use fixture::Fixture;
use std::{env, fs, process::Command};

fn main() {
    let mut args = env::args().skip(1);
    let name = args.next().expect("fixture name");
    let child = args.next();
    let marker = if child.is_some() { "first" } else { "second" };
    let fixture = Fixture::new(&name);
    fixture.git_init();
    fixture.write("marker", marker);
    fixture.commit("test: record the fixture owner");
    let intact = || {
        let file = fs::read_to_string(fixture.root().join("marker")).unwrap();
        let blob = fixture.git(&["show", "HEAD:marker"]);
        file == marker && blob == marker
    };
    assert!(intact(), "initial marker mismatch");

    if let Some(other) = child {
        let status = Command::new(env::current_exe().unwrap())
            .arg(other)
            .status()
            .expect("start the second process");
        assert!(status.success(), "second process failed");
        println!("{}", if intact() { "intact" } else { "lost" });
    }
}
"""


def trial(root):
    (root / "fixture.rs").write_bytes(SOURCE.read_bytes())
    (root / "main.rs").write_text(DRIVER)
    program = root / "driver"
    subprocess.run(
        ["rustc", "--edition=2024", "main.rs", "-o", program],
        cwd=root,
        env={**os.environ, "CARGO_MANIFEST_DIR": str(root)},
        check=True,
        timeout=30,
    )

    def pair(first, second):
        result = subprocess.run(
            [program, first, second],
            cwd=root,
            stdout=subprocess.PIPE,
            text=True,
            check=True,
            timeout=10,
        )
        if result.stdout not in ("intact\n", "lost\n"):
            raise RuntimeError("Expected one observation from the first process")
        return result.stdout == "lost\n"

    if pair("one", "two"):
        raise RuntimeError("The different-name control lost content")
    lost = sum(pair(f"case-{i}", f"case-{i}") for i in range(5))
    print(f"Different names passed. Same names lost content in {lost}/5 pairs.")
    return int(lost > 0)


if __name__ == "__main__":
    try:
        with TemporaryDirectory() as folder:
            sys.exit(trial(Path(folder).resolve()))
    except (OSError, RuntimeError, subprocess.SubprocessError) as error:
        print(error, file=sys.stderr)
        sys.exit(2)
