//! What `go list` says about the packages of a module, and which of them can run a changed one.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use crate::mutants::strays::has_word;

/// The question for `go list`: one line for a package.
pub(super) const FORMAT: &str = "{{.ImportPath}}\t{{.Dir}}\t{{.Name}}\t\
                                 {{join .GoFiles \" \"}} {{join .CgoFiles \" \"}}\t\
                                 {{join .TestGoFiles \" \"}} {{join .XTestGoFiles \" \"}}\t\
                                 {{join .Deps \" \"}}\t\
                                 {{join .TestImports \" \"}} {{join .XTestImports \" \"}}";

/// The question for `go list -test`: what the tests of a package load, directly or not.
pub(super) const LOADED: &str = "{{.ForTest}}\t{{join .Deps \" \"}}";

/// The package by which a program starts another one.
const EXEC: &str = "os/exec";

/// Words of a build line that name a system, a compiler or a habit, and no choice of the project.
const PLAIN_TAGS: [&str; 47] = [
    "aix",
    "android",
    "darwin",
    "dragonfly",
    "freebsd",
    "illumos",
    "ios",
    "js",
    "linux",
    "netbsd",
    "openbsd",
    "plan9",
    "solaris",
    "wasip1",
    "windows",
    "unix",
    "386",
    "amd64",
    "arm",
    "arm64",
    "loong64",
    "mips",
    "mips64",
    "mips64le",
    "mipsle",
    "ppc64",
    "ppc64le",
    "riscv64",
    "s390x",
    "sparc64",
    "wasm",
    "armbe",
    "arm64be",
    "ppc",
    "riscv",
    "s390",
    "sparc",
    "cgo",
    "gc",
    "gccgo",
    "race",
    "msan",
    "asan",
    "boringcrypto",
    "ignore",
    "tools",
    "appengine",
];

/// A package.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Package {
    pub(super) path: String,
    pub(super) folder: PathBuf,
    pub(super) is_program: bool,
    /// The files that this system builds.
    pub(super) files: BTreeSet<String>,
    /// The files of its tests that this system builds.
    pub(super) tests: BTreeSet<String>,
    deps: BTreeSet<String>,
    tested_with: BTreeSet<String>,
    /// Its tests can start a program, and that can be one with a changed package.
    pub(super) can_start: bool,
}

pub(super) fn package(line: &str) -> Option<Package> {
    let parts: Vec<&str> = line.split('\t').collect();
    let [path, folder, name, files, tests, deps, tested_with] = parts[..] else {
        return None;
    };
    let names = |text: &str| text.split_whitespace().map(str::to_owned).collect();
    Some(Package {
        path: path.to_owned(),
        folder: PathBuf::from(folder),
        is_program: name == "main",
        files: names(files),
        tests: names(tests),
        deps: names(deps),
        tested_with: names(tested_with),
        can_start: false,
    })
}

/// The packages whose tests can start a program, from the answer to [`LOADED`].
pub(super) fn starting(text: &str) -> BTreeSet<&str> {
    let lines = text.lines().filter_map(|line| line.split_once('\t'));
    // Without a name it is the package itself, or the frame around its tests, which loads all.
    let own = lines
        .filter(|(name, deps)| !name.is_empty() && deps.split_whitespace().any(|own| own == EXEC));
    own.map(|(name, _)| name).collect()
}

/// True for a file with a tag in its build line that somebody has to name.
pub(super) fn needs_tag(text: &str) -> bool {
    let mut lines = text
        .lines()
        .take_while(|line| !line.starts_with("package "));
    let Some(line) = lines.find_map(|line| line.strip_prefix("//go:build ")) else {
        return false;
    };
    let mut words = line.split(|own: char| !own.is_alphanumeric() && !"_.".contains(own));
    words.any(|word| !word.is_empty() && !word.starts_with("go1") && !PLAIN_TAGS.contains(&word))
}

/// True for a text whose tests can start a program.
pub(super) fn may_start(text: &str) -> bool {
    text.contains(EXEC)
}

/// The packages that use a `changed` one, with the changed ones, and those with tests that can run one
/// and are not changed themselves.
pub(super) fn users<'a>(
    all: &'a [Package],
    changed: &BTreeSet<&'a str>,
) -> (BTreeSet<&'a str>, Vec<Package>) {
    let uses = |own: &&Package| own.deps.iter().any(|name| changed.contains(&**name));
    let mut using: BTreeSet<&str> = all.iter().filter(uses).map(|own| &*own.path).collect();
    using.extend(changed);
    let tests = |own: &&Package| own.tested_with.iter().any(|name| using.contains(&**name));
    let testing: Vec<&str> = all.iter().filter(tests).map(|own| &*own.path).collect();
    using.extend(testing);
    let is_user = |own: &&Package| {
        let can_run = own.can_start || using.contains(&*own.path);
        !own.tests.is_empty() && !changed.contains(&*own.path) && can_run
    };
    let own = all.iter().filter(is_user).cloned().collect();
    (using, own)
}

/// The names of the tests in the text of a file. An example is one only with an output, so it is not
/// among them.
pub(super) fn names_in(text: &str) -> impl Iterator<Item = &str> {
    let names = text.lines().filter_map(|line| {
        let (name, rest) = line.strip_prefix("func ")?.split_once('(')?;
        let end = name.strip_prefix("Test").or(name.strip_prefix("Fuzz"))?;
        // `Testing` is no test, and generic functions have another form.
        let is_name = !end.starts_with(char::is_lowercase) && !end.contains('[');
        let takes = rest.contains("*testing.T)") || rest.contains("*testing.F)");
        (is_name && takes).then_some(name)
    });
    names.filter(|name| *name != "TestMain")
}

/// The modules among `files` that can load a `changed` one from the checkout: all of a workspace, and
/// those whose `go.mod` names one or another of these.
pub(super) fn others(
    checkout: &Path,
    changed: &BTreeSet<PathBuf>,
    files: &BTreeSet<PathBuf>,
) -> Vec<PathBuf> {
    let read = |path: PathBuf| std::fs::read_to_string(checkout.join(path)).unwrap_or_default();
    let has_workspace = files.iter().any(|file| file.ends_with("go.work"));
    let manifests = files.iter().filter(|file| file.ends_with("go.mod"));
    let manifests: BTreeMap<PathBuf, String> = manifests
        .map(|file| {
            let folder = file.parent().unwrap_or(Path::new("")).to_path_buf();
            (folder, read(file.clone()))
        })
        .collect();
    let name = |folder: &PathBuf| {
        let mut lines = manifests.get(folder)?.lines();
        lines.find_map(|line| Some(line.trim().strip_prefix("module ")?.trim().to_owned()))
    };
    let mut names: BTreeSet<String> = changed.iter().filter_map(name).collect();
    let mut all: Vec<PathBuf> = Vec::new();
    loop {
        let is_next = |(folder, text): &(&PathBuf, &String)| {
            let is_new = !changed.contains(*folder) && !all.contains(folder);
            is_new && (has_workspace || names.iter().any(|own| has_word(text, own)))
        };
        let next: Vec<PathBuf> = manifests
            .iter()
            .filter(is_next)
            .map(|(folder, _)| folder.clone())
            .collect();
        if next.is_empty() {
            return all;
        }
        names.extend(next.iter().filter_map(name));
        all.extend(next);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::Fixture;

    #[test]
    fn the_users_of_a_changed_package_have_tests_that_run_it() {
        let lines = [
            "m/a\t/r/a\ta\ta.go \ta_test.go \tfmt\t testing",
            "m/b\t/r/b\tmain\tb.go \tb_test.go \tm/a fmt\ttesting ",
            "m/c\t/r/c\tc\tc.go \t c_test.go\tfmt\t m/b",
            "m/d\t/r/d\td\td.go \t \tm/a\t ",
            "m/e\t/r/e\te\te.go \te_test.go \tfmt\t testing",
        ];
        let mut all: Vec<Package> = lines.iter().filter_map(|line| package(line)).collect();
        assert_eq!(all.len(), lines.len());
        let (using, own) = users(&all, &BTreeSet::from(["m/a"]));
        let names: Vec<&str> = own.iter().map(|own| &*own.path).collect();
        assert_eq!(names, ["m/b", "m/c"]);
        assert_eq!(using, BTreeSet::from(["m/a", "m/b", "m/c", "m/d"]));
        assert!(all[1].is_program && !all[0].is_program);
        all[4].can_start = true;
        let (_, more) = users(&all, &BTreeSet::from(["m/a"]));
        assert_eq!(more.last().unwrap().path, "m/e");
    }

    #[test]
    fn tests_that_can_start_a_program_are_known() {
        let text = "\tfmt os/exec\nm/a\tfmt os/exec io\nm/b\tfmt testing internal/os/execenv\n";
        assert_eq!(starting(text), BTreeSet::from(["m/a"]));
    }

    #[test]
    fn a_tag_that_the_project_has_made_is_known() {
        for text in [
            "//go:build strict\n\npackage a\n",
            "// Words.\n\n//go:build linux && !e2e_slow\npackage a\n",
        ] {
            assert!(needs_tag(text), "{text}");
        }
        for text in [
            "package a\n//go:build strict\n",
            "//go:build (linux || darwin) && go1.21 && !cgo\n\npackage a\n",
            "//go:build ignore\n\npackage main\n",
        ] {
            assert!(!needs_tag(text), "{text}");
        }
    }

    #[test]
    fn a_function_with_the_form_of_a_test_is_one() {
        let text = "func TestA(t *testing.T) {\nfunc Test(t *testing.T) {\nfunc TestMain(m *testing.M) {\n\
                    func Testing(t *testing.T) {\nfunc FuzzB(f *testing.F) {\nfunc TestHelp(a int) {\n\
                    // func TestNo(t *testing.T) {\n\tfunc TestIn(t *testing.T) {\n";
        assert_eq!(
            names_in(text).collect::<Vec<_>>(),
            ["TestA", "Test", "FuzzB"]
        );
    }

    #[test]
    fn other_modules_are_known_by_the_workspace_or_by_name() {
        let fixture = Fixture::new("mutants_go_modules");
        let all = [
            ("a/go.mod", "module x.test/a\n"),
            (
                "b/go.mod",
                "module x.test/b\nrequire x.test/a v0.0.0\nreplace x.test/a => ../a\n",
            ),
            ("c/go.mod", "module x.test/c\nrequire x.test/b v0.0.0\n"),
            ("d/go.mod", "module x.test/d\n"),
        ];
        for (path, text) in all {
            fixture.write(path, text);
        }
        let mut files: BTreeSet<PathBuf> =
            all.iter().map(|(path, _)| PathBuf::from(path)).collect();
        let changed = BTreeSet::from([PathBuf::from("a")]);
        let of = |own: &BTreeSet<PathBuf>| others(fixture.root(), &changed, own);
        assert_eq!(of(&files), [PathBuf::from("b"), PathBuf::from("c")]);
        files.insert("go.work".into());
        assert_eq!(of(&files).len(), 3);
    }
}
