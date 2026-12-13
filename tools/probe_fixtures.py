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
from typing import NamedTuple

SOURCE = Path(__file__).resolve().parents[1] / "runner/src/fixture.rs"
DRIVER = """
mod fixture;

use fixture::Fixture;
use std::{env, ffi::OsStr, fs, process::Command};

fn marker(fixture: &Fixture, expected: &[u8]) -> bool {
    let file = fixture.root().join("marker");
    file.try_exists().unwrap() && fs::read(file).unwrap() == expected
}

fn report_name(fixture: &Fixture, requested: &str) {
    let stable = fixture.root().file_name() == Some(OsStr::new(requested));
    println!("{}", if stable { "stable" } else { "renamed" });
}

fn same_process(drop_first: bool) -> bool {
    let name = "sample_project";
    let first = Fixture::new(name);
    first.write("marker", "first");
    assert!(marker(&first, b"first"), "initial marker mismatch");

    let second = Fixture::new(name);
    report_name(&first, name);
    report_name(&second, name);
    second.write("marker", "second");
    assert!(marker(&second, b"second"), "second marker mismatch");
    let separate = marker(&first, b"first") && first.root() != second.root();
    let survived = if drop_first {
        drop(first);
        marker(&second, b"second")
    } else {
        drop(second);
        marker(&first, b"first")
    };
    separate && survived
}

fn main() {
    let mut args = env::args().skip(1);
    let Some(name) = args.next() else {
        let newer_closed = same_process(false);
        let older_closed = same_process(true);
        println!("{}", if newer_closed && older_closed { "intact" } else { "lost" });
        return;
    };
    let child = args.next();
    let marker = if child.is_some() { "first" } else { "second" };
    let fixture = if env::var_os("PROBE_NORMALIZE_CHILD").is_some() {
        Fixture::new(&name.replace('-', "_"))
    } else {
        Fixture::new(&name)
    };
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
        let mut command = Command::new(env::current_exe().unwrap());
        let action = args.next();
        match action.as_deref() {
            Some("normalize") => { command.env("PROBE_NORMALIZE_CHILD", "1"); }
            Some("delete") | None => {}
            _ => panic!("unknown control"),
        }
        let status = command.arg(other).status().expect("start the second process");
        assert!(status.success(), "second process failed");
        if action.as_deref() == Some("delete") {
            fs::remove_file(fixture.root().join("marker")).expect("plant a deletion");
        }
        report_name(&fixture, &name);
        println!("{}", if intact() { "intact" } else { "lost" });
    } else {
        report_name(&fixture, &name);
    }
}
"""


class Observation(NamedTuple):
    renamed: bool
    lost: bool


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
        lines = result.stdout.splitlines()
        names = lines[:-1]
        if (
            len(names) != (2 if args else 4)
            or any(name not in ("stable", "renamed") for name in names)
            or lines[-1] not in ("intact", "lost")
        ):
            raise RuntimeError("Expected a result for each name and one marker result")
        if args[-1:] == ("normalize",) and names[0] != "renamed":
            raise RuntimeError("The probe missed the change to the child's name")
        return Observation("renamed" in names, lines[-1] == "lost")

    control = observe("one", "two")
    if control.lost:
        raise RuntimeError("The different-name control lost content")
    deletion = observe("removed", "other", "delete")
    if not deletion.lost:
        raise RuntimeError("The probe did not detect the planted deletion")
    if observe("parent", "child-project", "normalize").lost:
        raise RuntimeError("The name control lost content")
    local = observe()
    pairs = [observe(f"case-{i}", f"case-{i}") for i in range(5)]
    lost = sum(pair.lost for pair in pairs)
    renamed = any(case.renamed for case in [control, deletion, local, *pairs])
    print("Project name changed." if renamed else "Project name stable.")
    print("Same process lost content." if local.lost else "Same process passed.")
    print(
        f"Across processes, different names kept content. Same names lost content in {lost}/5 pairs."
    )
    return int(lost > 0 or local.lost or renamed)


if __name__ == "__main__":
    try:
        with TemporaryDirectory() as folder:
            sys.exit(trial(Path(folder).resolve()))
    except (OSError, RuntimeError, subprocess.SubprocessError) as error:
        print(error, file=sys.stderr)
        sys.exit(2)
