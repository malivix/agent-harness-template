//! `harness verify mutants` from the command to the answer, on a small crate.

#[path = "support/mod.rs"]
mod support;

#[cfg(test)]
#[cfg(unix)]
mod tests {
    use std::collections::BTreeMap;
    use std::path::{Path, PathBuf};
    use std::process::{Command, Output, Stdio};

    use super::support::Scratch;

    const PROJECT: &str = "version = 1\n[workspace]\nlayout = \"folder\"\nvcs = \"git\"\n";
    const GATES: &str = "version = 1\n[repo]\ndefault_branch = \"main\"\n\n[[fast]]\nid = \"none\"\n\
                         program = \"true\"\nparser = \"exit-code\"\nmeasure = \"QM-01\"\n";
    const QUALITY: &str = "version = 1\n[[row]]\nqm = \"QM-01\"\nstep = \"none\"\ntier = \"fast\"\n\
                           mode = \"gate\"\nstage = \"gate\"\nthreshold = \"0\"\ndirection = \"down\"\n\
                           tool = \"true\"\n";
    const CODE: &str = "pub fn is_small(size: u32) -> bool {\n    size < 10\n}\n\
                        pub fn is_old(age: u32) -> bool {\n    age < 7\n}\n\
                        #[cfg(test)]\nmod tests {\n    use super::*;\n    #[test]\n    fn small() {\n        \
                        assert!(is_small(3) && !is_small(30));\n    }\n    #[test]\n    fn old() {\n        \
                        assert!(is_old(6) && !is_old(7));\n    }\n}\n";
    /// Counts each start of Cargo in a place that a build can write.
    const CARGO: &str = "#!/bin/sh\n[ -z \"$CARGO_TARGET_DIR\" ] || echo \"$1\" >>\"$CARGO_TARGET_DIR/starts\"\n\
                         exec \"$REAL\" \"$@\"\n";

    fn write(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn git(root: &Path, args: &[&str]) {
        let done = Command::new("git")
            .current_dir(root)
            .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"])
            .args([
                "-c",
                "commit.gpgsign=false",
                "-c",
                "core.hooksPath=/dev/null",
            ])
            .args(args)
            .output()
            .unwrap();
        assert!(done.status.success(), "{args:?}: {done:?}");
    }

    /// The whole path of Cargo. With a bare name the script would find itself and never end.
    fn real_cargo() -> String {
        let named = PathBuf::from(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()));
        let path = std::env::var_os("PATH").unwrap();
        let mut all = std::env::split_paths(&path).map(|folder| folder.join(&named));
        let found = all
            .find(|file| file.is_absolute() && file.is_file())
            .unwrap();
        found.into_os_string().into_string().unwrap()
    }

    /// A crate on a branch with open edits: an edge without a test and one with a test.
    fn project(name: &str) -> Scratch {
        let scratch = Scratch::new(name);
        let root: &Path = &scratch;
        write(&root.join("harness/project.toml"), PROJECT);
        write(&root.join("harness/gates.toml"), GATES);
        write(&root.join("harness/quality.toml"), QUALITY);
        write(
            &root.join("Cargo.toml"),
            "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[workspace]\n",
        );
        write(&root.join("src/lib.rs"), "");
        write(
            &root.join(".gitignore"),
            "target\n.harness\n.artifacts\ntools\n",
        );
        git(root, &["init", "--quiet", "--initial-branch=main"]);
        git(root, &["add", "--all"]);
        git(root, &["commit", "--quiet", "-m", "feat: start"]);
        git(root, &["switch", "--quiet", "--create", "work"]);
        write(&root.join("note.md"), "# Note\n");
        git(root, &["add", "--all"]);
        git(root, &["commit", "--quiet", "-m", "docs: note"]);
        write(&root.join("src/lib.rs"), CODE);
        let cargo = root.join("tools/cargo");
        write(&cargo, &CARGO.replace("$REAL", &real_cargo()));
        let mode = std::os::unix::fs::PermissionsExt::from_mode(0o755);
        std::fs::set_permissions(&cargo, mode).unwrap();
        scratch
    }

    fn harness(root: &Path, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_harness"));
        let path = std::env::var_os("PATH").unwrap();
        let mut folders = vec![root.join("tools")];
        folders.extend(std::env::split_paths(&path));
        command
            .current_dir(root)
            .args(args)
            .env("PATH", std::env::join_paths(folders).unwrap())
            .env("XDG_CACHE_HOME", cache(root))
            .env_remove("CI")
            .env_remove("CARGO_TARGET_DIR");
        // CI names the event of its own pull request, which this project does not have.
        for (name, _) in std::env::vars_os() {
            if name.to_string_lossy().starts_with("GITHUB_") {
                command.env_remove(name);
            }
        }
        command
    }

    /// Outside of the project, as the cache folder of a user is.
    fn cache(root: &Path) -> PathBuf {
        root.parent().unwrap().join("cache")
    }

    fn text(output: &Output) -> String {
        let all = [&output.stdout[..], &output.stderr[..]].concat();
        String::from_utf8(all).unwrap()
    }

    /// Every file of the checkout but those of the runner itself.
    fn files(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
        let mut all = BTreeMap::new();
        let mut open = vec![root.to_path_buf()];
        while let Some(folder) = open.pop() {
            for entry in std::fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                let name = path.file_name().unwrap().to_str().unwrap().to_owned();
                // Each run copies the reports of its steps to `target/quality`.
                let is_report = path.ends_with("target/quality");
                if is_report || [".git", ".harness", ".artifacts"].contains(&&*name) {
                    continue;
                }
                if path.is_dir() {
                    open.push(path);
                } else {
                    all.insert(path.clone(), std::fs::read(&path).unwrap());
                }
            }
        }
        all
    }

    fn assert_unchanged(root: &Path, before: &BTreeMap<PathBuf, Vec<u8>>) {
        let now = files(root);
        let names = now.keys().chain(before.keys());
        let changed: Vec<_> = names
            .filter(|path| now.get(*path) != before.get(*path))
            .collect();
        assert!(changed.is_empty(), "{changed:?}");
    }

    /// False where this computer has no sandbox. Then the command says so and claims nothing.
    fn is_answered(printed: &str) -> bool {
        let is_missing = printed.contains("did not run") && printed.contains("sandbox");
        assert!(is_missing || !printed.contains("did not run"), "{printed}");
        has_sandbox(printed)
    }

    /// False where a sandbox is missing. CI says where that may not be.
    fn has_sandbox(printed: &str) -> bool {
        let is_missing = printed.contains("did not run") && printed.contains("sandbox");
        let is_needed = std::env::var_os("HARNESS_NEEDS_SANDBOX").is_some();
        assert!(!(is_missing && is_needed), "{printed}");
        !is_missing
    }

    /// The only room below the cache folder.
    fn room(root: &Path) -> PathBuf {
        let rooms = std::fs::read_dir(cache(root).join("harness/mutants")).unwrap();
        let mut rooms = rooms.map(|entry| entry.unwrap().path());
        rooms.find(|path| path.is_dir()).unwrap()
    }

    #[test]
    fn a_missing_test_is_a_warning_and_the_checkout_stays_as_it_is() {
        let root = project("mutants-named");
        let before = files(&root);
        let output = harness(&root, &["verify", "mutants"]).output().unwrap();
        let printed = text(&output);
        assert_eq!(output.status.code(), Some(0), "{printed}");
        assert_unchanged(&root, &before);
        if !is_answered(&printed) {
            return;
        }
        assert!(
            printed.contains("`size <= 10` in place of `size < 10`"),
            "{printed}"
        );
        assert!(printed.contains("src/lib.rs:2"), "{printed}");
        assert!(!printed.contains("age"), "{printed}");
        // `true` and `false` in place of a body are one change.
        assert!(printed.contains("3 of 4 changes noticed"), "{printed}");
        let starts = std::fs::read_to_string(room(&root).join("build/starts")).unwrap();
        let builds = starts.lines().filter(|line| *line == "test").count();
        assert_eq!(builds, 1, "one build for all changes: {starts}");
    }

    #[test]
    fn a_plain_run_does_not_try_anything() {
        let root = project("mutants-plain");
        let output = harness(&root, &["verify", "--skip", "agents-md"])
            .output()
            .unwrap();
        let printed = text(&output);
        assert_eq!(output.status.code(), Some(0), "{printed}");
        assert!(!printed.contains("mutant"), "{printed}");
        assert!(!cache(&root).join("harness/mutants").exists());
    }

    #[test]
    fn two_runs_at_the_same_time_give_the_same_answer() {
        let root = project("mutants-twice");
        let start = || {
            let mut command = harness(&root, &["verify", "mutants"]);
            command.stdout(Stdio::piped()).stderr(Stdio::piped());
            command.spawn().unwrap()
        };
        let both = [start(), start()].map(|run| run.wait_with_output().unwrap());
        for output in both {
            let printed = text(&output);
            assert_eq!(output.status.code(), Some(0), "{printed}");
            if is_answered(&printed) {
                assert!(printed.contains("1 not noticed"), "{printed}");
            }
        }
    }

    const PYTHON: &str = "import os\nimport shutil\n\n\ndef is_small(size):\n    return size < 10\n\n\n\
                          def is_old(age):\n    return age < 7\n\n\n\
                          def count(limit):\n    own = [0]\n    while True:\n        step(own)\n        \
                          if own[0] >= limit:\n            return own[0]\n\n\n\
                          def step(own):\n    own[0] += 1\n\n\n\
                          def clear(root, force):\n    if force:\n        \
                          shutil.rmtree(root, ignore_errors=True)\n";
    const PYTHON_TEST: &str = "from code_a import clear, count, is_old, is_small\n\n\n\
                               def test_small():\n    assert is_small(3) and not is_small(30)\n\n\n\
                               def test_old():\n    assert is_old(6) and not is_old(7)\n\n\n\
                               def test_count():\n    assert count(3) == 3\n\n\n\
                               def test_clear():\n    clear(\"ROOT\", False)\n";
    const GO: &str = "package a\n\nimport \"os\"\n\nfunc IsSmall(size int) bool {\n\treturn size < 10\n}\n\n\
                      func IsOld(age int) bool {\n\treturn age < 7\n}\n\n\
                      func Count(limit int) int {\n\town := 0\n\tfor {\n\t\tstep(&own)\n\t\t\
                      if own >= limit {\n\t\t\treturn own\n\t\t}\n\t}\n}\n\n\
                      func step(own *int) {\n\t*own++\n}\n\n\
                      func Clear(root string, force bool) {\n\tif force {\n\t\t_ = os.RemoveAll(root)\n\t}\n}\n";
    const GO_TEST: &str = "package a\n\nimport \"testing\"\n\n\
                           func TestSmall(t *testing.T) {\n\tif !IsSmall(3) || IsSmall(30) {\n\t\tt.Fatal()\n\t}\n}\n\n\
                           func TestOld(t *testing.T) {\n\tif !IsOld(6) || IsOld(7) {\n\t\tt.Fatal()\n\t}\n}\n\n\
                           func TestCount(t *testing.T) {\n\tif Count(3) != 3 {\n\t\tt.Fatal()\n\t}\n}\n\n\
                           func TestClear(t *testing.T) {\n\tClear(\"ROOT\", false)\n}\n";

    /// The same edge, loop and deleted folder in another language.
    fn harm(root: &Path, line: &str) {
        let before = files(root);
        let output = harness(root, &["verify", "mutants"]).output().unwrap();
        let printed = text(&output);
        assert_eq!(output.status.code(), Some(0), "{printed}");
        assert_unchanged(root, &before);
        if is_answered(&printed) {
            assert!(
                printed.contains("`size <= 10` in place of `size < 10`"),
                "{printed}"
            );
            assert!(printed.contains(line), "{printed}");
            assert!(!printed.contains("age"), "{printed}");
        }
    }

    /// A project with pytest in its `.venv` and no code yet.
    fn python_project(name: &str) -> Scratch {
        let root = project(name);
        write(&root.join(".venv/.gitignore"), "*\n");
        for args in [
            &["venv", "--quiet", "--offline", "--allow-existing", ".venv"][..],
            &[
                "pip",
                "install",
                "--quiet",
                "--offline",
                "--python",
                ".venv/bin/python",
                "pytest",
            ],
        ] {
            let done = Command::new("uv").current_dir(&*root).args(args).status();
            assert!(done.unwrap().success());
        }
        write(&root.join("src/lib.rs"), "");
        write(
            &root.join("pyproject.toml"),
            "[project]\nname = \"a\"\nversion = \"0.1.0\"\n",
        );
        root
    }

    #[test]
    #[ignore = "needs uv with pytest in its cache; run with --ignored"]
    fn python_finds_the_edge_and_survives_a_loop_and_a_deleted_folder() {
        let root = python_project("mutants-python");
        write(&root.join("code_a.py"), PYTHON);
        let folder = root.display().to_string();
        write(
            &root.join("tests/test_code_a.py"),
            &PYTHON_TEST.replace("ROOT", &folder),
        );
        harm(&root, "code_a.py:6");
    }

    /// The one test of the edge stands in a file that does not load, and nothing hides that.
    #[test]
    #[ignore = "needs uv with pytest in its cache; run with --ignored"]
    fn python_names_a_test_file_that_does_not_load_and_claims_nothing() {
        let root = python_project("mutants-python-broken");
        write(&root.join("code_a.py"), PYTHON);
        let edge = "import not_there\nfrom code_a import is_small\n\n\n\
                    def test_edge():\n    assert not is_small(10)\n";
        write(&root.join("tests/test_edge.py"), edge);
        let run = || text(&harness(&root, &["verify", "mutants"]).output().unwrap());
        let printed = run();
        if !has_sandbox(&printed) {
            return;
        }
        assert!(
            printed.contains("the tests do not load: tests/test_edge.py (ModuleNotFoundError"),
            "it is not a project without tests: {printed}"
        );
        write(&root.join("tests/test_code_a.py"), PYTHON_TEST);
        let named = run();
        assert!(!named.contains("no test notices"), "{named}");
        assert!(
            named.contains("these tests do not load: tests/test_edge.py"),
            "{named}"
        );
        assert!(named.contains("unknown: some tests do not load"), "{named}");
        assert!(!named.contains("--no-limit"), "{named}");
    }

    /// `LIMIT` is made while the tests load, and only `test_limit` reads it.
    #[test]
    #[ignore = "needs uv with pytest in its cache; run with --ignored"]
    fn python_tries_a_change_that_runs_while_the_tests_load() {
        let root = python_project("mutants-python-load");
        let code = "def half(size):\n    return 1 if size <= 8 else 2\n\n\nLIMIT = half(8)\n";
        write(&root.join("code_a.py"), code);
        let tests = "from code_a import LIMIT, half\n\n\ndef test_half():\n    assert half(3) == 1\n\n\n\
                     def test_limit():\n    assert LIMIT == 1\n";
        write(&root.join("tests/test_code_a.py"), tests);
        let printed = text(&harness(&root, &["verify", "mutants"]).output().unwrap());
        if is_answered(&printed) {
            assert!(printed.contains("2 of 2 changes noticed"), "{printed}");
        }
    }

    #[test]
    #[ignore = "needs Go; run with --ignored"]
    fn go_finds_the_edge_and_survives_a_loop_and_a_deleted_folder() {
        let root = project("mutants-go");
        write(&root.join("src/lib.rs"), "");
        write(&root.join("go.mod"), "module example.test/a\n\ngo 1.21\n");
        write(&root.join("a.go"), GO);
        let folder = root.display().to_string();
        write(&root.join("a_test.go"), &GO_TEST.replace("ROOT", &folder));
        harm(&root, "a.go:6");
    }

    /// The run about `root` prints `word`, and claims a missing test only when `word` does.
    fn assert_says(root: &Path, word: &str) {
        let printed = text(&harness(root, &["verify", "mutants"]).output().unwrap());
        if has_sandbox(&printed) {
            assert!(printed.contains(word), "{word}: {printed}");
            let is_claimed = printed.contains("no test notices");
            assert_eq!(is_claimed, word.contains("in place of"), "{printed}");
        }
    }

    /// A library with a weak test in `core`, whose edge a test in another project notices.
    #[test]
    #[ignore = "needs uv with pytest in its cache; run with --ignored"]
    fn python_asks_the_tests_of_a_project_that_uses_the_changed_one() {
        let root = python_project("mutants-python-sibling");
        let top = "[project]\nname = \"x\"\nversion = \"0.1.0\"\n";
        for (path, text) in [
            ("core/pyproject.toml", top),
            ("core/src/core_lib/__init__.py", ""),
            ("user/pyproject.toml", top),
            ("user/user_lib.py", "from core_lib.size import is_small\n"),
        ] {
            write(&root.join(path), text);
        }
        git(&root, &["add", "--all"]);
        git(&root, &["commit", "--quiet", "-m", "feat: projects"]);
        git(&root, &["branch", "--force", "main"]);
        git(
            &root,
            &["commit", "--quiet", "--allow-empty", "-m", "feat: next"],
        );
        let code = "def is_small(size):\n    return size < 10\n";
        write(&root.join("core/src/core_lib/size.py"), code);
        let weak = "from core_lib.size import is_small\n\n\ndef test_size():\n    \
                    assert is_small(3) and not is_small(30)\n";
        write(&root.join("core/tests/test_size.py"), weak);
        assert_says(&root, "`size <= 10` in place of `size < 10`");
        let strong =
            "from user_lib import is_small\n\n\ndef test_edge():\n    assert not is_small(10)\n";
        write(&root.join("user/tests/test_edge.py"), strong);
        assert_says(&root, "2 of 2 changes noticed");
        // A test that this project does not start is no test that passed.
        std::fs::remove_file(root.join("user/tests/test_edge.py")).unwrap();
        write(&root.join("user/tests/edge_tests.py"), strong);
        assert_says(
            &root,
            "user/tests/edge_tests.py (pytest does not look at it)",
        );
    }

    /// Both projects have a test with the same name, and only one of the two notices the edges. The one
    /// that is asked has to be the one that answers.
    #[test]
    #[ignore = "needs uv with pytest in its cache; run with --ignored"]
    fn python_never_takes_the_answer_of_another_project() {
        let root = python_project("mutants-python-names");
        let top = "[project]\nname = \"x\"\nversion = \"0.1.0\"\n[tool.pytest.ini_options]\n";
        let user = format!("{top}pythonpath = [\"../core\"]\n");
        write(&root.join("core/pyproject.toml"), top);
        write(&root.join("user/pyproject.toml"), &user);
        let edges = 0..8;
        let code = edges.clone().map(|at| {
            format!(
                "def is_small_{at}(size):\n    return size < {}\n\n\n",
                10 + at
            )
        });
        write(&root.join("core/sizes.py"), &code.collect::<String>());
        let test = |far: &dyn Fn(u32) -> u32| {
            let lines = edges.clone().map(|at| {
                format!(
                    "    assert sizes.is_small_{at}(1)\n    assert not sizes.is_small_{at}({})\n",
                    far(at)
                )
            });
            let lines: String = lines.collect();
            format!("import sizes\n\n\ndef test_edge():\n{lines}")
        };
        let [weak, strong] = [test(&|_| 99), test(&|at| 10 + at)];
        write(&root.join("core/tests/test_edge.py"), &weak);
        write(&root.join("user/tests/test_edge.py"), &strong);
        assert_says(&root, "16 of 16 changes noticed");
        write(&root.join("user/tests/test_edge.py"), &weak);
        assert_says(&root, "in place of");
        let printed = text(&harness(&root, &["verify", "mutants"]).output().unwrap());
        assert!(
            !has_sandbox(&printed) || printed.contains("8 not noticed"),
            "{printed}"
        );
    }

    /// Each of these tests notices the edge when the project runs it, and pytest alone does not.
    #[test]
    #[ignore = "needs uv with pytest in its cache; run with --ignored"]
    fn python_names_what_only_another_run_of_the_project_checks() {
        let top = "[project]\nname = \"a\"\nversion = \"0.1.0\"\n";
        let example = ">>> from code_a import is_small\n>>> is_small(10)\nFalse\n";
        let case = "import unittest\nfrom code_a import is_small\n\n\n";
        let base = "import unittest\n\n\nclass Base(unittest.TestCase):\n    pass\n";
        let own_base = "from help_a import Base\nfrom code_a import is_small\n\n\nclass Sizes(Base):\n    \
                        def test_edge(self):\n        self.assertFalse(is_small(10))\n";
        let loads = format!(
            "{case}class Size(unittest.TestCase):\n    def check(self):\n        \
             self.assertFalse(is_small(10))\n\n\ndef load_tests(loader, tests, pattern):\n    \
             return unittest.TestSuite([Size(\"check\")])\n"
        );
        let drops = "def pytest_collection_modifyitems(items):\n    \
                     items[:] = [own for own in items if \"slow\" not in own.name]\n";
        let cases = "import pytest\nfrom code_a import is_small\n\n\n\
                     @pytest.mark.parametrize(\"size\", [30, pytest.param(10, id=\"slow\")])\n\
                     def test_edge(size):\n    assert not is_small(size)\n";
        let ends = "import code_a\n\n\ndef pytest_sessionfinish(session):\n    \
                    if code_a.is_small(10):\n        session.exitstatus = 1\n";
        for (name, files, word) in [
            (
                "rst",
                &[
                    ("docs/use.rst", example),
                    (
                        "tox.ini",
                        "[testenv]\ncommands = pytest --doctest-glob=*.rst\n",
                    ),
                ][..],
                "docs/use.rst (its examples",
            ),
            (
                "base",
                &[("tests/help_a.py", base), ("tests/testedge.py", own_base)],
                "tests/testedge.py (pytest does not look at it)",
            ),
            (
                "loads",
                &[("tests/test_edge.py", &*loads)],
                "tests/test_edge.py::load_tests (pytest does not list it)",
            ),
            (
                "drops",
                &[("tests/conftest.py", drops), ("tests/test_edge.py", cases)],
                "test_edge[slow] (the settings of pytest leave it out)",
            ),
            (
                "ends",
                &[("tests/conftest.py", ends)],
                "tests/conftest.py (what it checks at the end",
            ),
        ] {
            let root = python_project(&format!("mutants-python-else-{name}"));
            write(&root.join("pyproject.toml"), top);
            write(&root.join("code_a.py"), PYTHON);
            write(&root.join("tests/test_code_a.py"), PYTHON_TEST);
            for (path, text) in files {
                write(&root.join(path), text);
            }
            assert_says(&root, word);
        }
    }

    #[test]
    #[ignore = "needs uv with pytest in its cache; run with --ignored"]
    fn python_names_each_test_that_leaves_itself_out() {
        let root = python_project("mutants-python-out");
        write(&root.join("code_a.py"), PYTHON);
        write(&root.join("tests/test_code_a.py"), PYTHON_TEST);
        let edge =
            "from code_a import is_small\n\n\ndef test_edge():\n    assert not is_small(10)\n";
        for (settings, before, word) in [
            (
                "",
                "import pytest\npytestmark = pytest.mark.skip\n",
                "skipped: tests/test_edge.py",
            ),
            (
                "",
                "import pytest\npytest.skip(allow_module_level=True)\n",
                "tests/test_edge.py (skipped)",
            ),
            (
                "addopts = \"-k 'not edge'\"\n",
                "",
                "test_edge.py::test_edge (the settings of pytest leave it out)",
            ),
            (
                "testpaths = [\"tests/test_code_a.py\"]\n",
                "",
                "tests/test_edge.py (pytest does not look at it)",
            ),
        ] {
            let top = "[project]\nname = \"a\"\nversion = \"0.1.0\"\n[tool.pytest.ini_options]\n";
            write(&root.join("pyproject.toml"), &format!("{top}{settings}"));
            write(&root.join("tests/test_edge.py"), &format!("{before}{edge}"));
            assert_says(&root, word);
        }
    }

    /// A module with a weak test, whose edge a test in another module notices.
    #[test]
    #[ignore = "needs Go; run with --ignored"]
    fn go_asks_the_tests_of_another_module_and_names_those_that_it_leaves_out() {
        let root = project("mutants-go-modules");
        let weak = "package a\n\nimport \"testing\"\n\nfunc TestSmall(t *testing.T) {\n\t\
                    if !IsSmall(3) || IsSmall(30) {\n\t\tt.Fatal()\n\t}\n}\n";
        let code = "package a\n\nfunc IsSmall(size int) bool {\n\treturn size < 10\n}\n";
        let strong = "package b\n\nimport (\n\t\"testing\"\n\n\t\"example.test/a\"\n)\n\n\
                      func TestEdge(t *testing.T) {\n\tif a.IsSmall(10) {\n\t\tt.Fatal()\n\t}\n}\n";
        for (path, text) in [
            ("src/lib.rs", ""),
            ("go.work", "go 1.21\n\nuse (\n\t./a\n\t./b\n)\n"),
            ("a/go.mod", "module example.test/a\n\ngo 1.21\n"),
            ("b/go.mod", "module example.test/b\n\ngo 1.21\n"),
            ("b/b.go", "package b\n"),
            ("a/a.go", code),
            ("a/a_test.go", weak),
        ] {
            write(&root.join(path), text);
        }
        assert_says(&root, "`size <= 10` in place of `size < 10`");
        write(&root.join("b/b_test.go"), strong);
        assert_says(&root, "2 of 2 changes noticed");
        let tagged = format!("//go:build slow\n\n{strong}");
        write(&root.join("b/b_test.go"), &tagged);
        assert_says(&root, "b/b_test.go (not for this build)");
        std::fs::remove_file(root.join("b/b_test.go")).unwrap();
        let part = weak.replace(
            "\tif !IsSmall(3)",
            "\tt.Run(\"edge\", func(t *testing.T) { t.Skip() })\n\tif !IsSmall(3)",
        );
        write(&root.join("a/a_test.go"), &part);
        assert_says(&root, "skipped: example.test/a.TestSmall");
    }

    /// None of these tests loads the changed package. The first one is asked in spite of that, and the
    /// others notice the edge in a run of their own.
    #[test]
    #[ignore = "needs Go; run with --ignored"]
    fn go_asks_what_starts_the_program_and_names_what_needs_a_tag() {
        let code = "package a\n\nfunc IsSmall(size int) bool {\n\treturn size < 10\n}\n";
        let weak = "package a\n\nimport \"testing\"\n\nfunc TestSmall(t *testing.T) {\n\t\
                    if !IsSmall(3) || IsSmall(30) || IsSmall(edge) {\n\t\tt.Fatal()\n\t}\n}\n";
        let main = "package main\n\nimport \"example.test/m/a\"\n\nfunc main() {\n\t\
                    if a.IsSmall(10) {\n\t\tpanic(1)\n\t}\n}\n";
        let starts = "package e2e\n\nimport (\n\t\"os/exec\"\n\t\"testing\"\n)\n\n\
                      func TestEdge(t *testing.T) {\n\t\
                      if err := exec.Command(\"go\", \"run\", \"../cmd/app\").Run(); err != nil {\n\t\t\
                      t.Fatal(err)\n\t}\n}\n";
        let tagged = format!("//go:build e2e\n\n{starts}");
        let other = "module example.test/e2e\n\ngo 1.21\n";
        let strict = "//go:build strict\n\npackage a\n\nconst edge = 10\n";
        let plain = "//go:build !strict\n\npackage a\n\nconst edge = 30\n";
        for (name, files, word) in [
            (
                "run",
                &[("e2e/e2e_test.go", starts)][..],
                "3 of 4 changes noticed",
            ),
            (
                "tag",
                &[("e2e/e2e_test.go", &*tagged)],
                "e2e/e2e_test.go (not for this build)",
            ),
            (
                "module",
                &[("e2e/go.mod", other), ("e2e/e2e_test.go", starts)],
                "e2e/e2e_test.go (it is in a module of its own)",
            ),
            (
                "value",
                &[("a/one_test.go", strict), ("a/two_test.go", plain)],
                "a/one_test.go (not for this build)",
            ),
            (
                "code",
                &[("a/one.go", strict), ("a/two.go", plain)],
                "a/one.go (it needs a build tag)",
            ),
        ] {
            let root = project(&format!("mutants-go-else-{name}"));
            write(&root.join("src/lib.rs"), "");
            write(&root.join("go.mod"), "module example.test/m\n\ngo 1.21\n");
            write(&root.join("a/a.go"), code);
            write(&root.join("a/a_test.go"), weak);
            write(&root.join("cmd/app/main.go"), main);
            if !files.iter().any(|(path, _)| path.starts_with("a/")) {
                write(
                    &root.join("a/edge_test.go"),
                    "package a\n\nconst edge = 30\n",
                );
            }
            for (path, text) in files {
                write(&root.join(path), text);
            }
            assert_says(&root, word);
        }
    }
}
