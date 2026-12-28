//! The Python projects of a checkout: those that changed, and those whose files name a changed module.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;

use crate::mutants::strays::{has_word, is_test};

/// Files that stand at the top of a project.
const TOPS: [&str; 6] = [
    "pyproject.toml",
    "setup.py",
    "setup.cfg",
    "pytest.ini",
    "tox.ini",
    "requirements.txt",
];

/// Files of code that say how the tests of a project start.
const SETTINGS: [&str; 4] = ["noxfile.py", "conftest.py", "conf.py", "runtests.py"];

/// The endings of other files that can say so. `Makefile` and `justfile` have none.
const SETTING_ENDINGS: [&str; 10] = [
    "", "toml", "cfg", "ini", "yml", "yaml", "sh", "mk", "json", "bat",
];

/// The endings of files that can have examples.
const TEXTS: [&str; 4] = ["py", "rst", "md", "txt"];

/// A file of settings is no larger.
const BYTES: u64 = 1 << 18;

/// The names by which `unittest` finds tests that have no name with `test` in front.
const UNNAMED: [&str; 2] = ["runTest", "load_tests"];

/// Stands for what a test file does when Python starts it as a program.
const MAIN: &str = "__main__";

/// Stands for what a file checks while it loads. It is no test of its own when pytest loads the file.
pub(super) const LOADING: &str = "";

/// Modules that each project can have. Their names say nothing.
const COMMON: [&str; 8] = [
    "setup", "conftest", "conf", "noxfile", "manage", "docs", "scripts", "examples",
];

/// A folder with tests of its own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Project {
    /// Relative to the checkout.
    pub(super) folder: PathBuf,
    pub(super) python: PathBuf,
    /// The folders from which its modules are loaded, its own first. Relative to the checkout.
    pub(super) from: Vec<PathBuf>,
    /// Arguments that turn plugins off.
    pub(super) without: Vec<String>,
    /// It holds a changed file.
    pub(super) is_changed: bool,
    /// Its test files with the names of their tests.
    pub(super) visible: BTreeMap<PathBuf, BTreeSet<String>>,
    /// The files with examples, when some tool of the project runs such ones.
    pub(super) examples: Vec<PathBuf>,
}

/// The projects around the `changed` files among all `files`: first those that hold one, then each that
/// uses one of these or another user. `tools` is where the environments are.
pub(super) fn projects(
    checkout: &Path,
    tools: &Path,
    changed: &[PathBuf],
    files: &BTreeSet<PathBuf>,
) -> Vec<Project> {
    let mut groups: BTreeMap<PathBuf, Vec<&PathBuf>> = BTreeMap::new();
    let is_python = |file: &&PathBuf| file.extension().is_some_and(|own| own == "py");
    for file in files.iter().chain(changed).filter(is_python) {
        groups
            .entry(project_of(checkout, file))
            .or_default()
            .push(file);
    }
    let read = |file: &Path| std::fs::read_to_string(checkout.join(file)).unwrap_or_default();
    let mut names: BTreeSet<String> = changed.iter().map(|own| name_of(checkout, own)).collect();
    let mut all: Vec<Project> = Vec::new();
    let mut from: BTreeSet<PathBuf> = BTreeSet::new();
    let mut is_first = true;
    loop {
        let is_next = |folder: &PathBuf, own: &[&PathBuf]| {
            if is_first {
                return changed.iter().any(|file| own.contains(&file));
            }
            let is_known = all.iter().any(|known| known.folder == *folder);
            let uses = |file: &&PathBuf| {
                let text = read(file);
                names.iter().any(|name| has_word(&text, name))
            };
            !is_known && own.iter().any(uses)
        };
        let next = groups.iter().filter(|(folder, own)| is_next(folder, own));
        let next: Vec<(PathBuf, Vec<&PathBuf>)> = next
            .map(|(folder, own)| (folder.clone(), own.clone()))
            .collect();
        if next.is_empty() {
            return all;
        }
        let before = from.clone();
        for (folder, own) in next {
            let mut mine: Vec<PathBuf> = vec![folder.clone(), folder.join("src")];
            let code = own.iter().filter(|file| !is_test(file));
            let code: Vec<&&PathBuf> = code.collect();
            let part: Vec<&&PathBuf> = if is_first {
                own.iter().filter(|file| changed.contains(file)).collect()
            } else {
                code.clone()
            };
            let above: BTreeSet<PathBuf> = part
                .iter()
                .map(|file| above_package(checkout, file))
                .collect();
            mine.extend(above);
            let new = code.iter().map(|file| name_of(checkout, file));
            names.extend(new.filter(|name| !COMMON.contains(&&**name)));
            from.extend(mine.iter().cloned());
            mine.extend(before.iter().cloned());
            let mut seen = BTreeSet::new();
            mine.retain(|path| seen.insert(path.clone()));
            all.push(Project {
                python: python_of(tools, &folder),
                examples: examples(checkout, &folder, files, &read),
                visible: visible(&own, &read),
                from: mine,
                folder,
                without: Vec::new(),
                is_changed: is_first,
            });
        }
        is_first = false;
    }
}

/// The files in `folder` with examples, when a file of settings names `doctest`: that tool can then run
/// each of them.
fn examples(
    checkout: &Path,
    folder: &Path,
    files: &BTreeSet<PathBuf>,
    read: &dyn Fn(&Path) -> String,
) -> Vec<PathBuf> {
    let ending = |file: &Path| {
        let ending = file.extension().unwrap_or_default();
        ending.to_string_lossy().into_owned()
    };
    let is_setting = |file: &&PathBuf| {
        let name = file.file_name().and_then(|name| name.to_str());
        let is_top = file.parent().is_some_and(|own| own.as_os_str().is_empty());
        let is_inside = is_top || file.starts_with(folder) || file.starts_with(".github");
        let is_kind = SETTING_ENDINGS.contains(&&*ending(file))
            || name.is_some_and(|name| SETTINGS.contains(&name));
        let meta = || checkout.join(file).metadata();
        is_inside && is_kind && meta().is_ok_and(|meta| meta.len() <= BYTES)
    };
    let mut settings = files.iter().filter(is_setting);
    if !settings.any(|file| read(file).contains("doctest")) {
        return Vec::new();
    }
    let own = files.iter().filter(|file| file.starts_with(folder));
    let own = own.filter(|file| TEXTS.contains(&&*ending(file)));
    let has_one = |text: &str| {
        text.lines()
            .any(|line| line.trim_start().starts_with(">>> "))
    };
    own.filter(|file| has_one(&read(file))).cloned().collect()
}

/// The test files among `own`, with the names of the tests in them.
fn visible(
    own: &[&PathBuf],
    read: &dyn Fn(&Path) -> String,
) -> BTreeMap<PathBuf, BTreeSet<String>> {
    let all = own.iter().filter(|file| is_test(file));
    let all = all.map(|file| ((*file).clone(), read(file)));
    // One with `assert_type` is for a type checker and runs nothing.
    let all = all.filter(|(_, text)| !text.contains("assert_type("));
    let all = all.map(|(file, text)| {
        let mut tests = tests_in(&text);
        if tests.is_empty() {
            tests.extend(script_in(&text).map(str::to_owned));
        }
        (file, tests)
    });
    all.filter(|(_, tests)| !tests.is_empty()).collect()
}

/// What a file without a test checks as a plain program.
fn script_in(text: &str) -> Option<&'static str> {
    let is_main = |line: &str| line.starts_with("if __name__") && line.contains(MAIN);
    if !text.contains("assert") {
        None
    } else if text.lines().any(is_main) {
        Some(MAIN)
    } else {
        let mut lines = text.lines();
        lines
            .any(|line| line.starts_with("assert "))
            .then_some(LOADING)
    }
}

/// The names of the tests in a text: functions that begin with `test` at the top or in a class for
/// tests. One inside of another function is no test.
fn tests_in(text: &str) -> BTreeSet<String> {
    #[expect(
        clippy::unwrap_used,
        reason = "the pattern is fixed, and a test uses it"
    )]
    static BLOCK: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^([ \t]*)(?:async\s+)?(def|class)\s+(\w+)\s*(.*)$").unwrap());
    let mut tests = BTreeSet::new();
    // The blocks around the line, each with its depth and whether a test can stand in it.
    let mut around: Vec<(usize, bool)> = Vec::new();
    let mut quote: Option<&str> = None;
    for line in text.lines() {
        if let Some(end) = quote {
            quote = (!line.contains(end)).then_some(end);
            continue;
        }
        let first = line.trim_start();
        if first.is_empty() || first.starts_with('#') {
            continue;
        }
        let depth = line.len() - first.len();
        around.retain(|(own, _)| *own < depth);
        for mark in ["\"\"\"", "'''"] {
            if line.matches(mark).count() % 2 == 1 {
                quote = Some(mark);
            }
        }
        let Some(own) = BLOCK.captures(line) else {
            continue;
        };
        let (name, rest) = (&own[3], &own[4]);
        let is_open = around.iter().all(|(_, is_open)| *is_open);
        if &own[2] == "class" {
            // `unittest` runs a class of any name when something above it is a `TestCase`.
            let is_plain = |base: &str| ["", "object", "Protocol", "ABC"].contains(&base.trim());
            let bases = rest.trim_start_matches('(').split([')', ':']).next();
            let has_base = |all: &str| all.split(',').any(|base| !is_plain(base));
            let is_tests = name.starts_with("Test") || bases.is_some_and(has_base);
            around.push((depth, is_tests));
        } else {
            if is_open && (name.starts_with("test") || UNNAMED.contains(&name)) {
                tests.insert(name.to_owned());
            }
            around.push((depth, false));
        }
    }
    tests
}

/// The name by which other code loads `file`: that of its outermost package, or its own.
fn name_of(checkout: &Path, file: &Path) -> String {
    let above = above_package(checkout, file);
    let below = file.strip_prefix(&above).unwrap_or(file);
    let first = below.iter().next().unwrap_or_default();
    Path::new(first)
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

/// The nearest folder above `file` that looks like a project, or the checkout.
fn project_of(checkout: &Path, file: &Path) -> PathBuf {
    let mut above = file.ancestors().skip(1);
    let own = above.find(|folder| {
        let has = |name: &&str| checkout.join(folder).join(name).is_file();
        TOPS.iter().any(has)
    });
    own.unwrap_or(Path::new("")).to_path_buf()
}

/// The folder from which the outermost package around `file` is loaded.
fn above_package(checkout: &Path, file: &Path) -> PathBuf {
    let mut above = file.ancestors().skip(1);
    let own = above.find(|folder| !checkout.join(folder).join("__init__.py").is_file());
    own.unwrap_or(Path::new("")).to_path_buf()
}

/// The Python of the project: that of its environment, or the one of the user.
fn python_of(checkout: &Path, folder: &Path) -> PathBuf {
    let places = [folder, Path::new("")];
    let mut all = places.iter().flat_map(|place| {
        [".venv", "venv"].map(|name| checkout.join(place).join(name).join("bin/python"))
    });
    all.find(|path| path.is_file())
        .unwrap_or_else(|| PathBuf::from("python3"))
}

/// The lines of `text` that only some systems or versions run.
pub(super) fn is_conditional(text: &str, line: u32) -> bool {
    #[expect(
        clippy::unwrap_used,
        reason = "the pattern is fixed, and a test uses it"
    )]
    static ASKS: LazyLock<Regex> = LazyLock::new(|| {
        let words = r"sys\.platform|os\.name|version_info|platform\.system|TYPE_CHECKING|environ";
        Regex::new(&format!(r"^\s*(?:el)?if\b.*(?:{words})")).unwrap()
    });
    let line = usize::try_from(line).unwrap_or(usize::MAX);
    let all: Vec<&str> = text.lines().take(line).collect();
    let depth = |own: &str| own.len() - own.trim_start().len();
    let mut last = all.last().map_or(0, |own| depth(own));
    let mut is_branch = false;
    for own in all.iter().rev().skip(1) {
        let first = own.trim_start();
        let here = depth(own);
        if first.is_empty() || here > last || (here == last && !is_branch) {
            continue;
        }
        // Above an `else` stands the question that it belongs to.
        if (here < last || is_branch) && ASKS.is_match(own) {
            return true;
        }
        if here < last {
            last = here;
            is_branch = false;
        }
        if first.starts_with("else") || first.starts_with("elif") {
            is_branch = true;
        } else if first.starts_with("if") {
            is_branch = false;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::Fixture;

    #[test]
    fn a_file_belongs_to_the_nearest_project_and_its_package_is_loaded_from_above() {
        let fixture = Fixture::new("mutants_python_project");
        fixture.write("pyproject.toml", "");
        fixture.write("tools/a/setup.cfg", "");
        fixture.write("tools/a/lib/pkg/__init__.py", "");
        fixture.write("tools/a/lib/pkg/deep/__init__.py", "");
        let file = Path::new("tools/a/lib/pkg/deep/x.py");
        assert_eq!(project_of(fixture.root(), file), Path::new("tools/a"));
        assert_eq!(
            above_package(fixture.root(), file),
            Path::new("tools/a/lib")
        );
        assert_eq!(name_of(fixture.root(), file), "pkg");
        assert_eq!(
            project_of(fixture.root(), Path::new("b/x.py")),
            Path::new("")
        );
        assert_eq!(
            python_of(fixture.root(), Path::new("")),
            Path::new("python3")
        );
    }

    #[test]
    fn a_project_that_uses_a_changed_module_is_known_with_its_tests() {
        let fixture = Fixture::new("mutants_python_users");
        let all = [
            ("core/pyproject.toml", ""),
            ("core/src/core_lib/__init__.py", ""),
            (
                "core/src/core_lib/a.py",
                "def f():\n    \"\"\"\n    >>> f()\n    \"\"\"\n",
            ),
            ("mid/setup.py", ""),
            ("mid/mid_lib.py", "from core_lib import a\n"),
            ("far/pyproject.toml", "[tool.x]\nrun = 'doctest'\n"),
            ("far/far.py", ">>> 1\n"),
            ("far/docs/use.rst", "Use it:\n\n    >>> 1\n    1\n"),
            ("far/docs/old.rst", "No >>> here\n"),
            (
                "far/tests/test_far.py",
                "import mid_lib\ndef test_far(): pass\n",
            ),
            ("alone/pyproject.toml", ""),
            ("alone/tests/test_alone.py", "def test_alone(): pass\n"),
        ];
        for (path, text) in all {
            fixture.write(path, text);
        }
        let files: BTreeSet<PathBuf> = all.iter().map(|(path, _)| PathBuf::from(path)).collect();
        let changed = [PathBuf::from("core/src/core_lib/a.py")];
        let found = projects(fixture.root(), fixture.root(), &changed, &files);
        let folders: Vec<_> = found
            .iter()
            .map(|own| {
                (
                    own.folder.to_str().unwrap(),
                    own.is_changed,
                    own.examples.len(),
                )
            })
            .collect();
        assert_eq!(
            folders,
            [("core", true, 0), ("mid", false, 0), ("far", false, 2)]
        );
        let far = &found[2];
        assert_eq!(far.visible.len(), 1);
        assert!(far.from.starts_with(&["far".into(), "far/src".into()]));
        assert!(far.from.contains(&"core/src".into()) && far.from.contains(&"mid".into()));
    }

    #[test]
    fn only_a_function_that_can_be_a_test_is_one() {
        let text = "import x\n\ndef test_top():\n    def test_inner():\n        pass\n\n\
                    class TestA(Base):\n    @mark\n    async def test_in_class(self):\n        pass\n\n\
                    class Own(unittest.TestCase):\n    def test_case(self): pass\n\n\
                    class Mixin:\n    def test_mixed(self): pass\n\n\
                    if on:\n    def test_if(): pass\n\
                    class Deep(own.Base):\n    def runTest(self): pass\n\n\
                    class Plain(object):\n    def test_plain(self): pass\n\n\
                    def load_tests(loader, tests, pattern): pass\n\
                    TEXT = '''\ndef test_text(): pass\n'''\n# def test_comment(): pass\n";
        let names: Vec<String> = tests_in(text).into_iter().collect();
        let all = [
            "load_tests",
            "runTest",
            "test_case",
            "test_if",
            "test_in_class",
            "test_top",
        ];
        assert_eq!(names, all);
    }

    #[test]
    fn a_test_file_that_is_a_plain_program_is_known() {
        assert_eq!(script_in("import a\nassert a.f(1)\n"), Some(LOADING));
        let main = "def main():\n    assert f(1)\nif __name__ == '__main__':\n    main()\n";
        assert_eq!(script_in(main), Some(MAIN));
        assert_eq!(script_in("def help(a):\n    assert a\n"), None);
    }

    #[test]
    fn a_line_for_another_system_is_known() {
        let text = "def f():\n    if sys.platform == 'win32':\n        a()\n    elif x:\n        b()\n    \
                    else:\n        c()\n    d()\n    if y:\n        e()\n";
        let own: Vec<u32> = (1..=10)
            .filter(|line| is_conditional(text, *line))
            .collect();
        assert_eq!(own, [3, 5, 7]);
    }
}
