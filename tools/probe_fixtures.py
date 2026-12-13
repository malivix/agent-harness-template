"""Check fixture names and content during overlapping tests.

Run python3 -B tools/probe_fixtures.py with rustc and Git on PATH.
Exit 0 means the cases passed, 1 means a name or content changed and 2 means invalid evidence.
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
use std::{env, ffi::OsStr, fs, process::Command};

fn marker(fixture: &Fixture, expected: &[u8]) -> bool {
    let file = fixture.root().join("marker");
    file.try_exists().unwrap() && fs::read(file).unwrap() == expected
}

fn same_process(drop_first: bool) -> (bool, bool) {
    let name = "sample_project";
    let first = Fixture::new(name);
    first.write("marker", "first");
    assert!(marker(&first, b"first"), "initial marker mismatch");

    let second = Fixture::new(name);
    let named = [&first, &second].iter().all(|f| {
        f.root().file_name() == Some(OsStr::new(name))
    });
    second.write("marker", "second");
    assert!(marker(&second, b"second"), "second marker mismatch");
    let separate = first.root() != second.root() && marker(&first, b"first");
    let survived = if drop_first {
        drop(first);
        marker(&second, b"second")
    } else {
        drop(second);
        marker(&first, b"first")
    };
    (named, separate && survived)
}

fn main() {
    let mut args = env::args().skip(1);
    let Some(name) = args.next() else {
        let results = [same_process(false), same_process(true)];
        let named = results.iter().all(|&(name, _)| name);
        let intact = results.iter().all(|&(_, content)| content);
        println!("{}", if named { "stable" } else { "renamed" });
        println!("{}", if intact { "intact" } else { "lost" });
        return;
    };
    let child = args.next();
    let marker = if child.is_some() { "first" } else { "second" };
    let fixture = Fixture::new(&name);
    fixture.git_init();
    fixture.write("marker", marker);
    fixture.commit("test: record the fixture owner");
    let intact = || {
        let file = fixture.root().join("marker");
        let head = fixture.root().join(".git/HEAD");
        if !file.try_exists().unwrap() || !head.try_exists().unwrap() {
            return false;
        }
        let bytes = fs::read(file).expect("read the marker");
        let entry = fixture.git(&["ls-tree", "HEAD", "--", "marker"]);
        !entry.is_empty()
            && fixture.git(&["show", "HEAD:marker"]) == marker
            && bytes == marker.as_bytes()
    };
    assert!(intact(), "initial marker mismatch");

    if let Some(other) = child {
        let status = Command::new(env::current_exe().unwrap())
            .arg(other)
            .status()
            .expect("start the second process");
        assert!(status.success(), "second process failed");
        if let Some(action) = args.next() {
            assert_eq!(action, "delete");
            fs::remove_file(fixture.root().join("marker")).expect("plant a deletion");
        }
        println!("{}", if intact() { "intact" } else { "lost" });
    }
}
"""


def trial(root):
    (root / "fixture.rs").write_bytes(SOURCE.read_bytes())
    (root / "main.rs").write_text(DRIVER)
    program = root / "driver"
    toolchain = {
        key: os.environ[key]
        for key in ("HOME", "PATH", "RUSTUP_HOME", "RUSTUP_TOOLCHAIN", "SYSTEMROOT")
        if key in os.environ
    }
    subprocess.run(
        ["rustc", "--edition=2024", "main.rs", "-o", program],
        cwd=root,
        env={**toolchain, "CARGO_MANIFEST_DIR": str(root)},
        check=True,
        timeout=30,
    )

    def observe(*args):
        result = subprocess.run(
            [program, *args],
            cwd=root,
            env={"PATH": os.environ["PATH"], "HOME": str(root)},
            stdout=subprocess.PIPE,
            text=True,
            check=True,
            timeout=10,
        )
        return result.stdout.splitlines()

    def pair(first, second, *actions):
        lines = observe(first, second, *actions)
        if lines not in (["intact"], ["lost"]):
            raise RuntimeError("Expected one observation from the first process")
        return lines == ["lost"]

    if pair("one", "two"):
        raise RuntimeError("The different-name control lost content")
    if not pair("removed", "other", "delete"):
        raise RuntimeError("The probe did not detect the planted deletion")
    local = observe()
    if (
        len(local) != 2
        or local[0] not in ("stable", "renamed")
        or local[1] not in ("intact", "lost")
    ):
        raise RuntimeError("Expected a project name result and a marker result")
    lost = sum(pair(f"case-{i}", f"case-{i}") for i in range(5))
    print("Project name changed." if local[0] == "renamed" else "Project name stable.")
    print(
        "Same process lost content." if local[1] == "lost" else "Same process passed."
    )
    print(
        f"Across processes, different names passed. Same names lost content in {lost}/5 pairs."
    )
    return int(lost > 0 or local != ["stable", "intact"])


if __name__ == "__main__":
    try:
        with TemporaryDirectory() as folder:
            sys.exit(trial(Path(folder).resolve()))
    except (OSError, RuntimeError, subprocess.SubprocessError) as error:
        print(error, file=sys.stderr)
        sys.exit(2)
