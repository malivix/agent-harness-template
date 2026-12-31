//! The `tests` row: a check that ran tests at the merge base is gone, and no other check runs the
//! tests of that part of the project (**Proposed**, `no-part-loses-its-tests`). A failing test
//! would else pass when its check goes with it.

use std::path::{Path, PathBuf};

use super::unchecked;
use crate::checks::test_integrity;
use crate::config::gates::{Action, GatesFile, Step};
use crate::exit::HarnessError;
use crate::parsers::SCRIPTS;
use crate::verify::packages::step_dir;
use crate::verify::render::{Row, RowKind, Shown};
use crate::walk;

/// The row ID.
pub(super) const ID: &str = "tests";

/// The language of the tests that a step runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tests {
    Rust,
    Python,
    Go,
    Script,
    /// The command does not say it, such as `make test`.
    Unknown,
}

impl Tests {
    fn extensions(self) -> Vec<&'static str> {
        match self {
            Self::Rust => vec!["rs"],
            Self::Python => vec!["py"],
            Self::Go => vec!["go"],
            Self::Script => SCRIPTS.to_vec(),
            Self::Unknown => {
                let all = [Self::Rust, Self::Python, Self::Go, Self::Script];
                all.into_iter().flat_map(Self::extensions).collect()
            }
        }
    }

    fn fits(self, other: Self) -> bool {
        self == other || self == Self::Unknown || other == Self::Unknown
    }
}

/// The programs that only run tests.
const RUNNERS: &[(&str, Tests)] = &[
    ("nextest", Tests::Rust),
    ("pytest", Tests::Python),
    ("unittest", Tests::Python),
    ("tox", Tests::Python),
    ("nox", Tests::Python),
    ("gotestsum", Tests::Go),
    ("vitest", Tests::Script),
    ("jest", Tests::Script),
    ("mocha", Tests::Script),
    ("ava", Tests::Script),
];

/// The programs that run tests with the word `test`, or a script with a name such as `test:unit`.
const LAUNCHERS: &[(&str, Tests)] = &[
    ("cargo", Tests::Rust),
    ("go", Tests::Go),
    ("npm", Tests::Script),
    ("pnpm", Tests::Script),
    ("yarn", Tests::Script),
    ("bun", Tests::Script),
    ("deno", Tests::Script),
    ("make", Tests::Unknown),
    ("just", Tests::Unknown),
    ("task", Tests::Unknown),
];

/// The programs that run a script file.
const INTERPRETERS: &[&str] = &["sh", "bash", "python", "python3", "node", "ruby", "perl"];

/// Which tests `step` runs, when it can fail a run. `None` for a step that runs none. A step for doc
/// examples alone is none.
fn tests_of(step: &Step) -> Option<Tests> {
    let Action::Program { program, args } = &step.action else {
        return None;
    };
    let words: Vec<&str> = std::iter::once(program)
        .chain(args)
        .flat_map(|word| word.split_whitespace())
        .map(|word| word.trim_matches(['"', '\'', ';', '(', ')']))
        .collect();
    let parser = step.parse.parser_of(&step.id);
    if step.report_only || parser == "doctest" || words.contains(&"--doc") {
        return None;
    }
    let by_parser = match parser {
        "test" | "test-all" => Some(Tests::Rust),
        "test-output" => Some(Tests::Script),
        "junit" => Some(Tests::Unknown),
        _ => None,
    };
    by_words(&words).or(by_parser)
}

/// True for a step that runs tests and can fail a run.
pub(super) fn runs_tests(step: &Step) -> bool {
    tests_of(step).is_some()
}

/// Which tests the command `words` runs, by the names in it.
fn by_words(words: &[&str]) -> Option<Tests> {
    let mut launcher = None;
    let mut interpreter = false;
    for (index, word) in words.iter().enumerate() {
        let name = word.rsplit('/').next().unwrap_or(word);
        let named = |list: &[(&str, Tests)]| {
            let found = list.iter().find(|(own, _)| *own == name);
            found.map(|(_, tests)| *tests)
        };
        if let Some(tests) = named(RUNNERS) {
            return Some(tests);
        }
        if name == "test" || name.starts_with("test:") {
            if launcher.is_some() {
                return launcher;
            }
        } else if name == "--test" && words.first().is_some_and(|first| first.ends_with("node")) {
            return Some(Tests::Script);
        }
        let is_script = index == 0 || interpreter;
        if is_script && !INTERPRETERS.contains(&name) && name.contains("test") {
            return Some(Tests::Unknown);
        }
        launcher = named(LAUNCHERS).or(launcher);
        // Its options stand before the script.
        interpreter =
            INTERPRETERS.contains(&name) || (interpreter && word.starts_with('-') && *word != "-c");
    }
    None
}

fn steps(gates: &GatesFile) -> impl Iterator<Item = (&Step, Tests)> {
    let all = gates.fast.iter().chain(&gates.full);
    all.filter_map(|step| tests_of(step).map(|tests| (step, tests)))
}

/// The row for the parts of the project at `root` whose tests a check ran in `base`, the gates file
/// of the merge base, and none runs in `branch`. `None` when there is no such part. A part whose code
/// is gone needs no test.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when a folder or a file cannot be read.
pub(super) fn row(
    root: &Path,
    base: &GatesFile,
    branch: &GatesFile,
) -> Result<Option<Row>, HarnessError> {
    let now: Vec<(&Step, Tests)> = steps(branch).collect();
    let mut lost: Vec<(&str, String)> = Vec::new();
    for (step, tests) in steps(base) {
        let dir = step_dir(step).unwrap_or(Path::new(""));
        // A command that does not say its language stands in for another one only when it is new.
        let is_new = |other: &Step| {
            let mut before = base.fast.iter().chain(&base.full);
            !before.any(|old| (&old.action, &old.dir) == (&other.action, &other.dir))
        };
        let fit: Vec<&Path> = now
            .iter()
            .filter(|(other, own)| {
                own.fits(tests)
                    && (*own != Tests::Unknown || tests == Tests::Unknown || is_new(other))
            })
            .map(|(other, _)| step_dir(other).unwrap_or(Path::new("")))
            .collect();
        if fit.iter().any(|other| dir.starts_with(other)) {
            continue;
        }
        let files = code_in(root, dir, tests)?;
        let below: Vec<&&Path> = fit.iter().filter(|other| other.starts_with(dir)).collect();
        let is_lost = if below.is_empty() {
            !files.is_empty()
        } else {
            // One check for each folder can take the place of one for all of them.
            let mut left = files
                .iter()
                .filter(|file| !below.iter().any(|own| file.starts_with(own)));
            left.try_fold(false, |found, file| {
                Ok::<bool, HarnessError>(found || holds_test(root, file)?)
            })?
        };
        if is_lost {
            let place = if dir.as_os_str().is_empty() {
                "the project".to_owned()
            } else {
                format!("`{}`", walk::path_text(dir))
            };
            lost.push((&step.id, place));
        }
    }
    Ok((!lost.is_empty()).then(|| lost_row(&lost)))
}

fn lost_row(lost: &[(&str, String)]) -> Row {
    let problems = lost.iter().map(|(id, place)| {
        let fact = format!("no check runs the tests of {place}: this change takes `{id}` out");
        let help = format!(
            "put `{id}` back in harness/gates.toml, or add another check that runs these tests and \
             can fail"
        );
        (fact, help)
    });
    let problems: Vec<(String, String)> = problems.collect();
    let mut shown = Shown::default();
    for (fact, help) in &problems {
        let mut one = Shown::new(ID, "tests without a check", fact, help);
        shown.result.clone_from(&one.result);
        shown.problems.append(&mut one.problems);
    }
    let lines = problems
        .into_iter()
        .flat_map(|(fact, help)| [fact, format!("fix: {help}")]);
    Row {
        id: ID.to_owned(),
        kind: RowKind::Fail,
        report_findings: None,
        did_not_finish: false,
        lines: lines.collect(),
        shown,
    }
}

/// The code files in `dir` that can hold such `tests`.
fn code_in(root: &Path, dir: &Path, tests: Tests) -> Result<Vec<PathBuf>, HarnessError> {
    let globs: Vec<String> = tests
        .extensions()
        .iter()
        .map(|end| format!("**/*.{end}"))
        .collect();
    let globs: Vec<&str> = globs.iter().map(String::as_str).collect();
    let mut files = walk::files(root, &globs)?;
    files.retain(|path| path.starts_with(dir) && !unchecked::is_support(path));
    Ok(files)
}

fn holds_test(root: &Path, file: &Path) -> Result<bool, HarnessError> {
    let full = root.join(file);
    let found = crate::config::present(&full, std::fs::read(&full))?;
    let text = found.unwrap_or_default();
    Ok(test_integrity::holds_test(
        file,
        &String::from_utf8_lossy(&text),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::Fixture;

    fn gates(steps: &[&str]) -> GatesFile {
        let head = "version = 1\n[repo]\ndefault_branch = \"main\"\n";
        let steps: Vec<String> = steps
            .iter()
            .enumerate()
            .map(|(index, step)| {
                let own = if step.contains("parser") {
                    ""
                } else {
                    "parser = \"exit-code\"\nmeasure = \"QM-38\"\n"
                };
                format!("[[fast]]\nid = \"s{index}\"\n{own}{step}\n")
            })
            .collect();
        GatesFile::from_toml(&format!("{head}{}", steps.concat())).unwrap()
    }

    #[test]
    fn a_step_that_runs_tests_is_known_by_its_command() {
        let of = |step: &str| tests_of(&gates(&[step]).fast[0]);
        for (step, tests) in [
            (
                "program = \"cargo\"\nargs = [\"nextest\", \"run\"]",
                Some(Tests::Rust),
            ),
            (
                "program = \"cargo\"\nargs = [\"+stable\", \"test\"]",
                Some(Tests::Rust),
            ),
            (
                "program = \"uv\"\nargs = [\"run\", \"pytest\"]",
                Some(Tests::Python),
            ),
            (
                "program = \"npm\"\nargs = [\"run\", \"test:unit\"]",
                Some(Tests::Script),
            ),
            (
                "program = \"node\"\nargs = [\"--test\"]",
                Some(Tests::Script),
            ),
            (
                "program = \"sh\"\nargs = [\"-c\", \"cd web && npm test\"]",
                Some(Tests::Script),
            ),
            (
                "program = \"make\"\nargs = [\"test\"]",
                Some(Tests::Unknown),
            ),
            (
                "program = \"python3\"\nargs = [\"-I\", \"tools/run_tests.py\"]",
                Some(Tests::Unknown),
            ),
            ("program = \"cargo\"\nargs = [\"test\", \"--doc\"]", None),
            (
                "program = \"cargo\"\nargs = [\"clippy\", \"--all-targets\"]",
                None,
            ),
            (
                "program = \"ruff\"\nargs = [\"check\", \"src\", \"tests\"]",
                None,
            ),
            ("program = \"mypy\"\nargs = [\"tests/test_a.py\"]", None),
            (
                "program = \"sh\"\nargs = [\"-c\", \"test -f README.md\"]",
                None,
            ),
            ("program = \"true\"", None),
            ("program = \"pytest\"\nreport_only = true", None),
        ] {
            assert_eq!(of(step), tests, "{step}");
        }
    }

    #[test]
    fn a_part_of_the_project_keeps_a_check_for_its_tests() {
        let fixture = Fixture::new("lost_tests");
        fixture.write("src/lib.rs", "#[test]\nfn one() {}\n");
        fixture.write("web/a.test.ts", "test('one', () => {});\n");
        fixture.write("tools/a.py", "x = 1\n");
        let rust = "program = \"cargo\"\nargs = [\"nextest\", \"run\"]";
        let python = "program = \"pytest\"";
        let web = "program = \"npm\"\nargs = [\"test\"]\ndir = \"web\"";
        let make = "program = \"make\"\nargs = [\"test\"]";
        let lint = "program = \"ruff\"\nargs = [\"check\", \"tests\"]";
        let lost = |base: &[&str], branch: &[&str]| -> Vec<String> {
            let row = row(fixture.root(), &gates(base), &gates(branch)).unwrap();
            row.map_or_else(Vec::new, |row| {
                assert!(row.kind.fails());
                row.lines.into_iter().step_by(2).collect()
            })
        };
        // Red: the only check for these tests goes, or can no longer fail.
        assert_eq!(
            lost(&[lint, rust], &[lint]),
            ["no check runs the tests of the project: this change takes `s1` out"]
        );
        assert_eq!(lost(&[rust, python], &[python]).len(), 1);
        assert_eq!(lost(&[rust, make], &[make]).len(), 1, "it was there before");
        assert!(lost(&[rust, web], &[rust])[0].contains("`web`"));
        let report = format!("{rust}\nreport_only = true");
        assert_eq!(lost(&[rust], &[&report]).len(), 1);
        assert_eq!(lost(&[rust], &["program = \"true\""]).len(), 1);

        // Fine: renamed, replaced, or done from a folder further up.
        let other = "program = \"cargo\"\nargs = [\"test\", \"--locked\"]";
        let root_web = "program = \"npx\"\nargs = [\"vitest\", \"run\"]";
        for (base, branch) in [
            (vec![lint, rust], vec![rust, lint]),
            (vec![rust], vec![other]),
            (vec![rust], vec![make]),
            (vec![web], vec![root_web]),
            (vec![lint], vec![]),
        ] {
            assert_eq!(lost(&base, &branch), [""; 0], "{base:?} {branch:?}");
        }

        // One check for each folder does it when no test stands elsewhere.
        let own = format!("{rust}\ndir = \"crates/a\"");
        fixture.write("crates/a/src/lib.rs", "#[test]\nfn one() {}\n");
        assert_eq!(lost(&[rust], &[&own]).len(), 1);
        fixture.write("src/lib.rs", "fn one() {}\n");
        assert_eq!(lost(&[rust], &[&own]), [""; 0]);

        // The part itself is gone.
        std::fs::remove_dir_all(fixture.root().join("web")).unwrap();
        assert_eq!(lost(&[rust, web], &[rust]), [""; 0]);
    }
}
