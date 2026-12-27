//! `cargo test`, whose lines `test <name> ... ok` have been the same for ten years.

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

use super::{Place, Results, Said};
use crate::engine::answer::Reason;
use crate::walk::path_text;

/// Which tests of a package belong to the change.
#[derive(Debug, Default)]
struct Wanted {
    /// The start of the names of unit tests: their module.
    modules: Vec<String>,
    /// Files below `tests/` that are a program each.
    programs: Vec<String>,
    /// A file that several tests can use.
    all: bool,
    /// The files with the names of their tests.
    names: Vec<(String, Vec<String>)>,
}

pub(super) fn run(place: &Place<'_>, files: &[&Path]) -> Result<Results, Reason> {
    let mut packages: BTreeMap<PathBuf, Wanted> = BTreeMap::new();
    let is_package = |folder: &Path| {
        let text = std::fs::read_to_string(folder.join("Cargo.toml"));
        text.is_ok_and(|text| text.lines().any(|line| line.trim() == "[package]"))
    };
    for file in files {
        let package = place.nearest(file, is_package).ok_or(Reason::ToolAbsent)?;
        let below = file.strip_prefix(&package).unwrap_or(file);
        let text = std::fs::read_to_string(place.tree.join(file));
        let text = text.map_err(|_error| Reason::Unreadable)?;
        let own = packages.entry(package).or_default();
        own.add(below);
        own.names.push((path_text(file), tests_in(&text).collect()));
    }
    let mut results = Results::new();
    for (package, wanted) in packages {
        let mut own = Results::new();
        for words in wanted.calls(&place.tree.join(&package)) {
            let mut cargo = place.tool("cargo")?;
            cargo.current_dir(place.tree.join(&package));
            cargo
                .args(["test", "--offline", "--no-fail-fast"])
                .args(words);
            let ended = place.run(&cargo)?;
            own.extend(read(&ended.text).ok_or(Reason::ToolFailed)?);
        }
        let open: Vec<String> = wanted.not_run(&own).cloned().collect();
        let name = |test: String| format!("{}{test}", prefix(&package));
        results.extend(own.into_iter().map(|(test, said)| (name(test), said)));
        results.extend(open.into_iter().map(|file| (file, Said::Open)));
    }
    Ok(results)
}

/// The names of the functions with a mark such as `#[test]`, `#[tokio::test]` or `#[test_case(1)]`.
pub(super) fn tests_in(text: &str) -> impl Iterator<Item = String> + '_ {
    let mut is_marked = false;
    text.lines().filter_map(move |line| {
        let line = line.trim_start();
        if let Some(mark) = line.strip_prefix("#[") {
            let path = mark.split(['(', ']', ' ', '=']).next().unwrap_or_default();
            is_marked |= path.contains("test");
        }
        let (_, name) = line.split_once("fn ").filter(|_| is_marked)?;
        is_marked = false;
        let end = name.find(|own: char| !own.is_alphanumeric() && own != '_');
        Some(name[..end.unwrap_or(name.len())].to_owned())
    })
}

fn prefix(package: &Path) -> String {
    let name = package.file_name().map(|name| name.to_string_lossy());
    name.map_or_else(String::new, |name| format!("{name}: "))
}

impl Wanted {
    fn add(&mut self, below: &Path) {
        let mut parts: Vec<String> = below
            .with_extension("")
            .components()
            .map(|part| part.as_os_str().to_string_lossy().into_owned())
            .collect();
        let first = parts.first().cloned().unwrap_or_default();
        let last = parts.last().cloned().unwrap_or_default();
        match (&*first, parts.len()) {
            ("src", 2..) => {
                if matches!(&*last, "mod" | "lib" | "main") {
                    parts.pop();
                }
                // A program below `src/bin` starts a tree of modules of its own.
                if parts.get(1).is_some_and(|part| part == "bin") {
                    self.all = true;
                }
                parts.push(String::new());
                self.modules.push(parts[1..].join("::"));
            }
            ("tests", 2) => self.programs.push(last),
            ("tests", 3) if last == "main" => self.programs.push(parts.swap_remove(1)),
            _ => self.all = true,
        }
    }

    /// The files with a test that is not in `results`, and those with helpers alone, unless all
    /// tests of the package ran.
    fn not_run(&self, results: &Results) -> impl Iterator<Item = &String> {
        let ran = results.keys().filter_map(|name| name.rsplit(": ").next());
        let ran: HashSet<String> = ran
            .flat_map(|name| name.split("::"))
            .map(str::to_owned)
            .collect();
        let is_known = !ran.is_empty() && self.all;
        let files = self.names.iter().filter(move |(_, tests)| {
            tests.is_empty() && !is_known || !tests.iter().all(|name| ran.contains(name))
        });
        files.map(|(file, _)| file)
    }

    /// The words for each call of `cargo test`.
    fn calls(&self, package: &Path) -> Vec<Vec<String>> {
        let words = |all: &[&str]| all.iter().map(|&word| word.to_owned()).collect::<Vec<_>>();
        if self.all {
            return vec![words(&["--tests"])];
        }
        let mut calls = Vec::new();
        if !self.modules.is_empty() {
            let has_library = package.join("src/lib.rs").is_file();
            let mut own = words(if has_library {
                &["--lib", "--bins"]
            } else {
                &["--bins"]
            });
            // An empty module is the top one, and then all tests are below it.
            if self.modules.iter().all(|module| !module.is_empty()) {
                own.push("--".to_owned());
                own.extend(self.modules.iter().cloned());
            }
            calls.push(own);
        }
        if !self.programs.is_empty() {
            let own = self.programs.iter();
            let own = own.flat_map(|name| ["--test".to_owned(), name.clone()]);
            calls.push(own.collect());
        }
        calls
    }
}

/// `None` when no test program came to its end: then something did not build.
fn read(text: &str) -> Option<Results> {
    let mut results = Results::new();
    let mut program = "";
    let mut has_end = false;
    for line in text.lines() {
        let line = line.trim_end();
        if let Some(rest) = line.trim_start().strip_prefix("Running ") {
            program = rest.split(" (").next().unwrap_or(rest);
        } else if line.starts_with("test result: ") {
            has_end = true;
        } else if let Some((name, end)) = line
            .strip_prefix("test ")
            .and_then(|rest| rest.split_once(" ... "))
        {
            let name = name.trim_end_matches(" - should panic");
            let said = match end {
                "ok" => Said::Green,
                "FAILED" => Said::Red,
                _ if end.starts_with("ignored") => Said::Open,
                _ => continue,
            };
            results.insert(format!("{program}: {name}"), said);
        }
    }
    let does_not_build = text.contains("\nerror: could not compile");
    (has_end && !does_not_build).then_some(results)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_names_its_tests() {
        let calls = |files: &[&str]| {
            let mut wanted = Wanted::default();
            for file in files {
                wanted.add(Path::new(file));
            }
            let calls = wanted.calls(Path::new("no-such-folder"));
            calls
                .iter()
                .map(|words| words.join(" "))
                .collect::<Vec<_>>()
        };
        assert_eq!(calls(&["src/a/b/tests.rs"]), ["--bins -- a::b::tests::"]);
        assert_eq!(calls(&["src/a/mod.rs", "src/c.rs"]), ["--bins -- a:: c::"]);
        assert_eq!(calls(&["src/lib.rs", "src/c.rs"]), ["--bins"]);
        assert_eq!(
            calls(&["tests/a.rs", "tests/b/main.rs"]),
            ["--test a --test b"]
        );
        assert_eq!(calls(&["tests/common/mod.rs", "tests/a.rs"]), ["--tests"]);
    }

    #[test]
    fn a_mark_names_a_test() {
        let text = "#[test]\n#[should_panic]\nfn one() {}\nfn helper() {}\n    #[tokio::test(a = 1)]\n    \
                    async fn two() {}\n#[test] fn three() {}\n#[cfg(test)]\nfn four() {}\n#[rstest]\n\
                    pub fn five<T>() {}\n// #[test]\nfn six() {}\n";
        let names: Vec<String> = tests_in(text).collect();
        assert_eq!(names, ["one", "two", "three", "five"]);
    }

    #[test]
    fn a_program_that_did_not_build_is_no_answer() {
        let good = "     Running unittests src/lib.rs (target/debug/deps/a-1)\n\nrunning 3 tests\n\
                    test a::one ... ok\ntest a::two ... FAILED\ntest a::three ... ignored\n\n\
                    test result: FAILED. 1 passed; 1 failed\n";
        let results = read(good).unwrap();
        let name = |test: &str| format!("unittests src/lib.rs: a::{test}");
        let wanted = [
            (name("one"), Said::Green),
            (name("two"), Said::Red),
            (name("three"), Said::Open),
        ];
        assert_eq!(results, Results::from(wanted));
        assert_eq!(
            read(&format!("{good}\nerror: could not compile `b`\n")),
            None
        );
        assert_eq!(read("test a::one ... ok\n"), None);
        assert_eq!(read(""), None);
    }
}
