//! The tests of Python: pytest, with a plugin that says which test runs.
//!
//! The tests are loaded once, and each mutant runs in a fork of that process. When the tests start a
//! thread while they load, a fork is not safe, and each mutant gets a process of its own.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use serde::Deserialize;
use serde_json::json;

use super::Refusal;
use super::shop::Shop;
use super::suite::{Attempt, Built, End, Reach, Stop, Suite, Test, Told};
use crate::engine::answer::Reason;

mod server;

use server::{Server, Servers};

const SWITCH: &str = include_str!("python/switch.py.txt");
const PLUGIN: &str = include_str!("python/plugin.py.txt");
const CODE: &str = include_str!("python/code.py");
const START: &str = include_str!("python/start.py.txt");

/// Files that stand at the top of a project.
const TOPS: [&str; 6] = [
    "pyproject.toml",
    "setup.py",
    "setup.cfg",
    "pytest.ini",
    "tox.ini",
    "requirements.txt",
];

/// Compiles each file and names the first place where it is wrong.
const COMPILE: &str = r#"
import sys
for path in sys.argv[1:]:
    data = open(path, "rb").read()
    try:
        compile(data, path, "exec", dont_inherit=True)
    except SyntaxError as error:
        lines = data.splitlines(keepends=True)
        line = max((error.lineno or 1), 1)
        text = lines[line - 1].decode("utf-8", "replace") if line <= len(lines) else ""
        start = sum(map(len, lines[: line - 1]))
        print(f"{path}\t{start + len(text[: max((error.offset or 1) - 1, 0)].encode())}")
"#;

/// The answers about the tools: which plugins of pytest stand in the way.
const TOOLS: &str = "import importlib.util as u, pytest; \
                     print(*(name for name in ('xdist', 'pytest_cov') if u.find_spec(name)))";

/// A folder with tests of its own.
#[derive(Debug)]
struct Project {
    /// Relative to the checkout.
    folder: PathBuf,
    python: PathBuf,
    /// The folders from which its modules are loaded, relative to the checkout.
    from: BTreeSet<PathBuf>,
    /// Arguments that turn plugins off.
    without: Vec<String>,
}

/// The tests of the changed projects.
#[derive(Debug)]
pub(super) struct Python<'a> {
    shop: &'a Shop<'a>,
    projects: Vec<Project>,
    files: Vec<PathBuf>,
    /// The names of the changed modules.
    near: BTreeSet<String>,
    servers: Servers,
    /// The files and classes of tests that do not load.
    unloaded: Vec<String>,
}

/// What the plugin says about the tests of a project.
#[derive(Debug, Deserialize)]
struct Listed {
    tests: Vec<String>,
    broken: Vec<String>,
}

impl<'a> Python<'a> {
    /// The projects around the changed `files`.
    pub(super) fn new(shop: &'a Shop<'a>, files: &[PathBuf]) -> Self {
        let mut projects: Vec<Project> = Vec::new();
        for file in files {
            let folder = project_of(shop.checkout, file);
            let from = [
                folder.clone(),
                folder.join("src"),
                above_package(shop.checkout, file),
            ];
            if let Some(known) = projects.iter_mut().find(|own| own.folder == folder) {
                known.from.extend(from);
                continue;
            }
            projects.push(Project {
                python: python_of(shop.tools, &folder),
                folder,
                from: from.into_iter().collect(),
                without: Vec::new(),
            });
        }
        let stem = |file: &PathBuf| Some(file.file_stem()?.to_string_lossy().into_owned());
        Self {
            shop,
            projects,
            files: files.to_vec(),
            near: files.iter().filter_map(stem).collect(),
            servers: Servers::default(),
            unloaded: Vec::new(),
        }
    }

    fn home(&self) -> PathBuf {
        self.shop.room.build().join("python")
    }

    /// pytest in the mode `mode` for the project `at`, with the files `paths` or all of them.
    fn pytest(&self, at: usize, mode: &str, paths: &BTreeSet<&str>) -> Command {
        let own = &self.projects[at];
        let tree = self.shop.room.tree();
        let folder = tree.join(&own.folder);
        let from = own.from.iter().map(|from| tree.join(from));
        let path = std::env::join_paths(std::iter::once(self.home()).chain(from));
        let mut command = self.shop.tool(&own.python);
        command
            .current_dir(&folder)
            .env("PYTHONPATH", path.unwrap_or_default())
            .env("HARNESS_MODE", mode)
            .env("HARNESS_RUN", self.shop.room.run())
            .env("HARNESS_CHECKOUT", self.shop.checkout)
            .env("HARNESS_COPY", self.shop.room.folder())
            .env("OBJC_DISABLE_INITIALIZE_FORK_SAFETY", "YES")
            .env("PYTHONHASHSEED", "0")
            .args(["-m", "pytest", "-q", "-p", "_zz_plugin"])
            .args(["-p", "no:cacheprovider", "-p", "no:randomly"])
            .args(&own.without)
            .args(paths);
        command
    }

    /// Writes what is asked of a process in the mode `mode`. The plugin sees it only when it is whole.
    fn ask(&self, mode: &str, ask: &serde_json::Value) -> Option<()> {
        let path = self.shop.room.run().join(format!("ask-{mode}"));
        let part = path.with_extension("new");
        std::fs::write(&part, ask.to_string()).ok()?;
        std::fs::rename(&part, &path).ok()
    }

    /// What the plugin wrote about the tests at `own`, which were asked in this order.
    fn said(&self, own: &[usize]) -> Said {
        let path = self.shop.room.run().join("said");
        let text = std::fs::read(&path).unwrap_or_default();
        let _read = std::fs::remove_file(&path);
        let text = String::from_utf8_lossy(&text).into_owned();
        let mut said = Said::default();
        for line in text.lines() {
            let mut parts = line.split('\t');
            let test = parts
                .next()
                .and_then(|at| own.get(at.parse::<usize>().ok()?));
            let Some(&test) = test else {
                said.is_whole |= line == "end";
                continue;
            };
            let word = parts.next().unwrap_or_default();
            let seconds = parts.next().and_then(|number| number.parse().ok());
            said.tests
                .push((test, word.to_owned(), seconds.unwrap_or(0.0)));
        }
        said
    }

    /// One process for the tests `own` of the project `at`.
    fn once(
        &self,
        (tests, at, own): (&[Test], usize, &[usize]),
        (mutant, stop, until): (u32, Stop, Instant),
        reach: Option<&Path>,
    ) -> Result<Said, End> {
        let names: Vec<&str> = own.iter().map(|test| &*tests[*test].name).collect();
        let paths = names.iter().filter_map(|name| name.split("::").next());
        let mut command = self.pytest(at, "once", &paths.collect());
        if let Some(reach) = reach {
            command.env("HARNESS_REACH", reach);
        }
        let ask = json!({"mutant": mutant, "stop": stop == Stop::AtFirst, "tests": names});
        self.ask("once", &ask).ok_or(End::Late)?;
        // Code that runs while the tests load has the mutant too.
        command.env("HARNESS_MUTANT", mutant.to_string());
        let (_text, status) = self.shop.test(&command, &[], until, |_| false);
        let mut said = self.said(own);
        if status.is_err() {
            said.is_late = true;
        }
        Ok(said)
    }

    /// The tests `own` of the project `at` in a fork. `None` when it has to be a new process.
    fn forked(
        &self,
        (tests, at, own): (&[Test], usize, &[usize]),
        (mutant, stop, until): (u32, Stop, Instant),
    ) -> Option<Said> {
        let start = || {
            let paths = tests.iter().filter(|test| test.program == at);
            let paths = paths.filter_map(|test| test.name.split("::").next());
            let command = self.pytest(at, "serve", &paths.collect());
            let (held, log) = self.shop.held(&command, "server")?;
            Server::start(held, log, &self.shop.room.run().join("ready"), until)
        };
        self.servers.with(at, start, |server| {
            let names: Vec<&str> = own.iter().map(|test| &*tests[*test].name).collect();
            let number = server.next();
            let left = until.saturating_duration_since(Instant::now());
            let ask = json!({
                "mutant": mutant,
                "stop": stop == Stop::AtFirst,
                "tests": names,
                "number": number,
                "seconds": left.as_secs_f64(),
            });
            self.ask("serve", &ask)?;
            let done = self.shop.room.run().join(format!("done-{number}"));
            // It stops the fork itself. When it says nothing after that, it is gone.
            let word = server.wait(&done, until + Duration::from_secs(2));
            let mut said = self.said(own);
            said.is_late = word.as_deref() == Some("late");
            Some((said, word.is_some()))
        })
    }

    /// The parts of `asked` for each project.
    fn parts(&self, tests: &[Test], asked: &[usize]) -> Vec<(usize, Vec<usize>)> {
        let of = |at: usize| {
            let own = asked
                .iter()
                .copied()
                .filter(|test| tests[*test].program == at);
            (at, own.collect::<Vec<_>>())
        };
        let all = (0..self.projects.len()).map(of);
        all.filter(|(_, own)| !own.is_empty()).collect()
    }
}

/// The process in which tests run.
#[derive(Clone, Copy, Debug)]
enum Start {
    /// A fork of one that has loaded the tests without the mutant, when that is safe.
    Loaded,
    /// A new one, which loads them with the mutant.
    New,
}

/// What the plugin said.
#[derive(Debug, Default)]
struct Said {
    /// A test, its word and its seconds.
    tests: Vec<(usize, String, f64)>,
    /// It came to its end.
    is_whole: bool,
    is_late: bool,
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

impl Suite for Python<'_> {
    fn add_switch(&mut self, _files: &mut BTreeMap<PathBuf, String>) -> Result<(), Refusal> {
        let home = self.home();
        let files = [
            ("_zz_mutants.py", SWITCH),
            ("_zz_plugin.py", PLUGIN),
            // Python runs it at its start, also in the programs that a test starts.
            ("sitecustomize.py", START),
        ];
        let write = || -> std::io::Result<()> {
            std::fs::create_dir_all(&home)?;
            for (name, text) in files {
                std::fs::write(home.join(name), text)?;
            }
            Ok(())
        };
        write().map_err(|error| Refusal::new(format!("cannot write the plugin: {error}"), ""))
    }

    fn build(&mut self, until: Instant) -> Result<Built, Refusal> {
        let tree = self.shop.room.tree();
        for at in 0..self.projects.len() {
            let mut command = self.shop.tool(&self.projects[at].python);
            command
                .args(["-c", TOOLS])
                .current_dir(self.shop.room.folder());
            let ended = self.shop.build(&command, &[], until);
            let ended = ended.ok().filter(|ended| ended.status == 0);
            let Some(ended) = ended else {
                let python = self.projects[at].python.display();
                let why = format!("pytest is not installed for {python}");
                return Err(Refusal::new(
                    why,
                    "install it in the `.venv` of the project",
                ));
            };
            let has = |name: &str| ended.text.split_whitespace().any(|own| own == name);
            let mut without = Vec::new();
            if has("xdist") {
                without.extend(["-n".to_owned(), "0".to_owned()]);
            }
            if has("pytest_cov") {
                without.push("--no-cov".to_owned());
            }
            self.projects[at].without = without;
        }
        let Some(first) = self.projects.first() else {
            return Ok(Built::Ready);
        };
        let mut command = self.shop.tool(&first.python);
        command.args(["-c", COMPILE]).args(&self.files);
        command.current_dir(&tree);
        let ended = self.shop.build(&command, &[], until);
        let ended = ended.map_err(|reason| Refusal::new(reason.text(), ""))?;
        let place = |line: &str| {
            let (path, byte) = line.split_once('\t')?;
            Some((PathBuf::from(path), byte.parse().ok()?))
        };
        let refused: Vec<_> = ended.text.lines().filter_map(place).collect();
        Ok(if refused.is_empty() {
            Built::Ready
        } else {
            Built::Refused(refused)
        })
    }

    fn tests(&mut self, until: Instant) -> Result<Vec<Test>, Refusal> {
        let mut all = Vec::new();
        for at in 0..self.projects.len() {
            let command = self.pytest(at, "list", &BTreeSet::new());
            let (text, status) = self.shop.test(&command, &[], until, |_| false);
            let list = self.shop.room.run().join("tests");
            let listed = std::fs::read(&list).ok();
            let listed = listed.and_then(|own| serde_json::from_slice::<Listed>(&own).ok());
            let _read = std::fs::remove_file(&list);
            let Some(listed) = listed else {
                let why = match status {
                    Err(Reason::Deadline) => "it took all the time".to_owned(),
                    _ => last_line(&text),
                };
                let why = format!("pytest does not load the tests: {why}");
                return Err(Refusal::new(why, "make `pytest --collect-only` pass first"));
            };
            self.unloaded.extend(listed.broken);
            let names = listed.tests.into_iter();
            all.extend(names.map(|name| Test { program: at, name }));
        }
        Ok(all)
    }

    fn unloaded(&self) -> Vec<String> {
        self.unloaded.clone()
    }

    fn is_near(&self, test: &Test) -> bool {
        let file = test.name.split("::").next().unwrap_or_default();
        let stem = Path::new(file).file_stem().unwrap_or_default();
        let stem = stem.to_string_lossy();
        let own = stem.strip_prefix("test_").or(stem.strip_suffix("_test"));
        own.is_some_and(|own| self.near.contains(own))
    }

    fn reach(&self, tests: &[Test], asked: &[usize], until: Instant) -> Reach {
        let file = self.shop.room.run().join("reach");
        let mut all = Reach::default();
        for (at, own) in self.parts(tests, asked) {
            let run = (0, Stop::AtEnd, until);
            let said = self.once((tests, at, &own), run, Some(&file));
            let said = said.unwrap_or_default();
            let mut open: Vec<usize> = own.clone();
            for (test, word, seconds) in said.tests {
                open.retain(|other| *other != test);
                match &*word {
                    "ignored" => all.ignored.push(test),
                    _ => all.told.push(Told {
                        test,
                        passed: word == "passed",
                        seconds,
                    }),
                }
            }
            all.lost.extend(open);
            let notes = std::fs::read(&file).unwrap_or_default();
            let _read = std::fs::remove_file(&file);
            for line in String::from_utf8_lossy(&notes).lines() {
                let mut parts = line.split('\t');
                let (word, id) = (parts.next(), parts.next().and_then(|id| id.parse().ok()));
                let place = parts.next().and_then(|text| text.parse::<usize>().ok());
                let test = place.and_then(|place| own.get(place).copied());
                match (word, id, test) {
                    (Some("ran"), Some(id), Some(test)) => all.pairs.push((id, test)),
                    // It ran while the tests were loaded.
                    (Some("ran"), Some(id), None) => all.outside.push((id, at)),
                    (Some("both"), Some(id), _) => all.both.push(id),
                    (Some("other"), Some(id), Some(test)) => all.infected.push((id, test)),
                    _ => {}
                }
            }
        }
        all
    }

    fn code(&self, path: &Path, until: Instant) -> Option<String> {
        let mut command = self.shop.tool(&self.projects.first()?.python);
        command.args(["-c", CODE]).arg(path);
        command.current_dir(self.shop.room.tree());
        let ended = self.shop.build(&command, &[], until).ok()?;
        (ended.status == 0).then_some(ended.text)
    }

    fn fault(&self) -> Option<Refusal> {
        let text = std::fs::read(self.shop.room.run().join("outside")).ok()?;
        let files: Vec<String> = serde_json::from_slice(&text).ok()?;
        let first = files.first()?;
        let own = Path::new(first).strip_prefix(self.shop.checkout).ok()?;
        Some(Refusal::new(
            format!(
                "the tests load {} from the project and not from its copy",
                own.display()
            ),
            "let pytest find the code by its folder: `pythonpath` in its settings",
        ))
    }

    fn attempt(&self, mutant: u32, of: (&[Test], &[usize]), stop: Stop, until: Instant) -> Attempt {
        self.ask_with(mutant, of, (stop, until), Start::Loaded)
    }

    fn attempt_from_start(
        &self,
        mutant: u32,
        of: (&[Test], &[usize]),
        stop: Stop,
        until: Instant,
    ) -> Attempt {
        self.ask_with(mutant, of, (stop, until), Start::New)
    }
}

impl Python<'_> {
    /// Runs the tests with `mutant` on.
    fn ask_with(
        &self,
        mutant: u32,
        (tests, asked): (&[Test], &[usize]),
        (stop, until): (Stop, Instant),
        start: Start,
    ) -> Attempt {
        let mut all = Attempt {
            passed: Vec::new(),
            failed: Vec::new(),
            end: End::Whole,
        };
        if self.shop.room.clean().is_err() {
            all.end = End::Late;
            return all;
        }
        for (at, own) in self.parts(tests, asked) {
            let (what, how) = ((tests, at, &own[..]), (mutant, stop, until));
            let forked = match start {
                Start::Loaded => self.forked(what, how),
                Start::New => None,
            };
            let said = match forked {
                Some(said) => said,
                None => self.once(what, how, None).unwrap_or_default(),
            };
            // A file that does not load with the mutant has no test to ask.
            let is_silent = said.tests.len() < own.len();
            for (test, word, _) in said.tests {
                if word == "failed" {
                    all.failed.push(test);
                } else {
                    all.passed.push(test);
                }
            }
            if said.is_late {
                all.end = End::Late;
            } else if !said.is_whole || (is_silent && all.failed.is_empty()) {
                all.end = End::Broke;
            }
            if all.end != End::Whole || (stop == Stop::AtFirst && !all.failed.is_empty()) {
                break;
            }
        }
        all
    }
}

fn last_line(text: &str) -> String {
    let line = text.lines().rfind(|line| !line.trim().is_empty());
    line.unwrap_or("it says nothing").trim().to_owned()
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
        assert_eq!(
            project_of(fixture.root(), Path::new("b/x.py")),
            Path::new("")
        );
        assert_eq!(
            python_of(fixture.root(), Path::new("")),
            Path::new("python3")
        );
    }
}
