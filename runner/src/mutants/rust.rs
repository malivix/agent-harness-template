//! The tests of Rust: the switch is a module in each crate of a changed package, and the name of the
//! thread says which test runs.
//!
//! All tests of the changed packages are asked and those of each package that uses one, also in another
//! workspace, with the examples in their documentation. The text of the packages says which tests a
//! plain build leaves out. Those get a build with all features, and what is then still missing is named.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use super::Refusal;
use super::list::Numbered;
use super::sandbox::Localhost;
use super::shop::Shop;
use super::suite::{Attempt, Built, End, Marks, More, Reach, Stop, Suite, Test, Told};
use crate::engine::answer::Reason;
use docs::Examples;
use packages::{Crate, Goal, Packages, Workspace};

mod docs;
mod output;
mod packages;
mod seed;
mod seen;

const SWITCH: &str = include_str!("rust/switch.rs.txt");

/// Lints do not matter here, and one that forbids something would stop the build. Cargo runs it only
/// for the packages of the project, so those from outside stay as they were built.
const WRAPPER: &str = "#!/bin/sh\ncase \" $* \" in\n*\" --cap-lints \"*) exec \"$@\" ;;\nesac\n\
                       exec \"$@\" --cap-lints allow\n";

/// The most arguments with names of tests for one program. A system has a limit for all of them.
const NAMES: usize = 4_000;

/// The note about how long the programs below `tests/` take to build.
const MORE: &str = "more-seconds";

/// The tests beside the code, those of the library aside: not each package has one.
const PRODUCT: &[&str] = &["--bins"];

/// What a build is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    /// The tests beside the changed code.
    Product,
    /// All tests of the changed packages.
    Changed,
    /// Those of the packages that use them.
    Users,
}

/// A program with tests.
#[derive(Clone, Debug)]
struct Program {
    path: PathBuf,
    /// The folder in which Cargo would start it.
    folder: PathBuf,
    name: String,
    version: String,
    /// Its first file, relative to the checkout.
    root: PathBuf,
    /// It is one test, which passes when it ends well.
    is_whole: bool,
    /// It stands for the examples in the documentation, each a program of its own.
    examples: Option<Examples>,
}

/// The programs of a build, or where the compiler refused the text.
type Programs = Result<Vec<Program>, Vec<(PathBuf, usize)>>;

/// How many seconds an example takes, about. Nobody measures it.
const EXAMPLE: f64 = 0.05;

/// Takes the output of a program with the positions of its tests, and says whether to go on.
type Take<'a> = &'a mut dyn FnMut(&[usize], &str, Result<i32, Reason>) -> bool;

/// The tests of the changed packages, and of those that use them.
#[derive(Debug)]
pub(super) struct Rust<'a> {
    shop: &'a Shop<'a>,
    all: Packages,
    /// The paths of modules that the change touches, such as `tree::store::`.
    near: Vec<String>,
    programs: Vec<Program>,
    /// The tests beside the changed code.
    known: Vec<Test>,
    /// Folders `target` in the copy, where tests may write.
    scratch: Vec<PathBuf>,
    /// The programs that do not list their tests.
    unloaded: Vec<String>,
    /// Tests that nobody asks, each with the reason.
    unasked: Vec<String>,
    /// The time was over before each program had listed its tests.
    is_cut: bool,
}

impl<'a> Rust<'a> {
    /// The packages around the `changed` files among all `files` of the project.
    ///
    /// # Errors
    ///
    /// When Cargo does not know them.
    pub(super) fn new(
        shop: &'a Shop<'a>,
        changed: &[PathBuf],
        files: &BTreeSet<PathBuf>,
    ) -> Result<Self, Refusal> {
        let mut all = Packages::new(shop.checkout, changed, files)?;
        let targets = all.workspaces.iter();
        let targets = targets.flat_map(|own| own.targets(shop.checkout));
        let crates = all.workspaces.iter().flat_map(|own| &own.crates);
        let mut near = Vec::new();
        for own in crates {
            let source = own.folder.join("src");
            let inside = changed
                .iter()
                .filter_map(|file| file.strip_prefix(&source).ok());
            near.extend(inside.map(module_of));
        }
        Ok(Self {
            shop,
            near,
            programs: Vec::new(),
            known: Vec::new(),
            scratch: targets.map(|own| shop.room.tree().join(own)).collect(),
            unloaded: Vec::new(),
            unasked: std::mem::take(&mut all.unasked),
            is_cut: false,
            all,
        })
    }

    /// Builds one `part` of the tests, and gives the programs.
    fn programs(&self, part: Part, until: Instant) -> Result<Programs, Refusal> {
        let mut all = Vec::new();
        for own in &self.all.workspaces {
            let crates: Vec<&Crate> = match part {
                Part::Product | Part::Changed => own.crates.iter().collect(),
                Part::Users => own.users.iter().collect(),
            };
            if crates.is_empty() {
                continue;
            }
            let which = if part == Part::Product {
                PRODUCT
            } else {
                &["--tests"]
            };
            match self.programs_of(own, &crates, which, until)? {
                Ok(found) => all.extend(found),
                Err(places) => return Ok(Err(places)),
            }
        }
        Ok(Ok(all))
    }

    /// `cargo test` for `crates` of `own` in the copy, which stops after the build.
    fn cargo_test(&self, own: &Workspace, crates: &[&Crate]) -> Command {
        let tree = self.shop.room.tree();
        let mut cargo = self.shop.tool("cargo");
        cargo
            .current_dir(tree.join(&own.folder))
            .env(
                "RUSTC_WORKSPACE_WRAPPER",
                self.shop.room.build().join("wrap"),
            )
            .args(["test", "--offline", "--locked"]);
        if self.all.workspaces.len() > 1 {
            // A package of one workspace is one from outside for the other.
            cargo.env("RUSTC_WRAPPER", self.shop.room.build().join("wrap"));
        }
        for package in crates {
            cargo.args(["-p", &package.spec(&tree)]);
        }
        // The same for each build, else Cargo builds the changed packages again.
        for package in &own.crates {
            for setting in ["opt-level=0", "debug=false"] {
                let key = format!("profile.dev.package.{}.{setting}", package.name);
                cargo.args(["--config", &key]);
            }
        }
        cargo
    }

    fn programs_of(
        &self,
        own: &Workspace,
        crates: &[&Crate],
        which: &[&str],
        until: Instant,
    ) -> Result<Programs, Refusal> {
        let mut cargo = self.cargo_test(own, crates);
        cargo
            .args(["--no-run", "--message-format=json"])
            .args(which);
        // Cargo stops when it is asked for a library and no package has one.
        if which == PRODUCT && crates.iter().any(|package| package.has_library) {
            cargo.arg("--lib");
        }
        let ended = self.shop.build(&cargo, &[], until);
        let ended = ended.map_err(|reason| {
            if reason == Reason::Deadline {
                return Refusal::new(
                    "the build took all the time",
                    "run it again: what is built stays, so the next build is short",
                );
            }
            cargo_failed(reason.text())
        })?;
        let lines = output::messages(&ended.text);
        let tree = self.shop.room.tree();
        if ended.status == 0 {
            let found = lines.programs.into_iter().filter_map(|(id, path, root)| {
                let package = crates.iter().find(|package| package.is_named(&id))?;
                Some(Program {
                    path,
                    folder: tree.join(&package.folder),
                    name: package.name.clone(),
                    version: package.version.clone(),
                    root: root.strip_prefix(&tree).map(Path::to_path_buf).ok()?,
                    is_whole: false,
                    examples: None,
                })
            });
            return Ok(Ok(found.collect()));
        }
        if lines.errors.is_empty() {
            return Err(cargo_failed(&output::last_error(&ended.text)));
        }
        let places = lines.errors.into_iter();
        let places = places.map(|(file, byte)| (own.folder.join(file), byte));
        Ok(Err(places.collect()))
    }

    /// Builds the examples in the documentation of `package`. `None` when it has none.
    fn examples(
        &self,
        own: &Workspace,
        package: &Crate,
        until: Instant,
    ) -> Result<Option<Program>, Refusal> {
        let room = self.shop.room;
        let folder = room.build().join("docs").join(&package.name);
        room.forget(&folder);
        let made = room.folder_at(&folder);
        made.map_err(|error| cargo_failed(&error.to_string()))?;
        let mut cargo = self.cargo_test(own, &[package]);
        cargo
            .arg("--doc")
            .env("RUSTDOC", room.build().join("rustdoc"))
            .env("HARNESS_DOCS", &folder);
        if package.has_features {
            cargo.arg("--all-features");
        }
        let ended = self.shop.build(&cargo, &[], until);
        let ended = ended.map_err(|reason| cargo_failed(reason.text()))?;
        let entries = std::fs::read_dir(&folder).into_iter().flatten().flatten();
        let has_program = |entry: &std::fs::DirEntry| entry.path().join("rust_out").is_file();
        let names = entries.filter(has_program).map(|entry| entry.file_name());
        let names: Vec<String> = names.filter_map(|name| name.into_string().ok()).collect();
        let tree = room.tree();
        let line = |file: &str, at: usize| {
            // `rustdoc` names a file from the workspace on, and an older one from the package on.
            let bases = [&own.folder, &package.folder].map(|base| tree.join(base).join(file));
            let text = bases
                .iter()
                .find_map(|path| std::fs::read_to_string(path).ok())?;
            text.lines().nth(at.checked_sub(1)?).map(str::to_owned)
        };
        let found = docs::examples(&ended.text, &folder, &names, &line);
        if found.all.is_empty() && found.broken.is_empty() {
            return if ended.status == 0 {
                Ok(None)
            } else {
                Err(cargo_failed(&output::last_error(&ended.text)))
            };
        }
        Ok(Some(Program {
            path: folder,
            folder: room.tree().join(&package.folder),
            name: package.name.clone(),
            version: package.version.clone(),
            root: PathBuf::new(),
            is_whole: false,
            examples: Some(found),
        }))
    }

    /// Makes a lock file in the copy when the project has none.
    fn lock(&self, own: &Workspace, until: Instant) -> Result<(), Refusal> {
        let folder = self.shop.room.tree().join(&own.folder);
        if folder.join("Cargo.lock").exists() {
            return Ok(());
        }
        let mut cargo = self.shop.tool("cargo");
        cargo
            .current_dir(&folder)
            .args(["generate-lockfile", "--offline"]);
        let ended = self.shop.build(&cargo, &[folder], until);
        match ended {
            Ok(ended) if ended.status == 0 => Ok(()),
            Ok(ended) => Err(cargo_failed(&output::last_error(&ended.text))),
            Err(reason) => Err(cargo_failed(reason.text())),
        }
    }

    /// The names of the tests in the programs from `first` on.
    fn list(&mut self, first: usize, until: Instant) -> Vec<Test> {
        let mut all = Vec::new();
        let mut whole = Vec::new();
        for (at, program) in self.programs.iter().enumerate().skip(first) {
            if let Some(own) = &program.examples {
                all.extend(own.all.keys().map(|name| Test {
                    program: at,
                    name: name.clone(),
                }));
                continue;
            }
            let mut command = self.command(program);
            command.args(["--list", "--format", "terse"]);
            // One with a harness of its own can fail to know the question.
            let end = until.min(Instant::now() + Duration::from_secs(10));
            let (text, status) = self.shop.test(&command, &self.scratch, end, |_| false);
            if status != Ok(0) && Instant::now() >= until {
                self.is_cut = true;
                continue;
            }
            if status != Ok(0) {
                self.unloaded.push(program.file_name());
                continue;
            }
            let names = text.lines().filter_map(|line| line.strip_suffix(": test"));
            let before = all.len();
            all.extend(names.map(|name| Test {
                program: at,
                name: name.to_owned(),
            }));
            let is_own = |goal: &&Goal| goal.root == program.root;
            let is_custom = self.goals().find(is_own).is_some_and(|goal| goal.is_custom);
            if is_custom && all.len() == before {
                // It does not know the question. Cargo takes its end for the answer, and so do we.
                whole.push(at);
                all.push(Test {
                    program: at,
                    name: program.name.clone() + "/" + &program.short_name(),
                });
            }
        }
        for at in whole {
            self.programs[at].is_whole = true;
        }
        all
    }

    /// Everything that Cargo makes a test program from.
    fn goals(&self) -> impl Iterator<Item = &Goal> {
        let spaces = self.all.workspaces.iter();
        let crates = spaces.flat_map(|own| own.crates.iter().chain(&own.users));
        crates.flat_map(|own| &own.goals)
    }

    /// The tests in the text of `goal` that no program has listed, with `listed` from all of them.
    fn missing<'g>(&self, goal: &'g Goal, listed: &[Test]) -> Vec<&'g str> {
        let is_own = |test: &&Test| {
            let own = self.programs.get(test.program);
            own.is_some_and(|own| own.root == goal.root && own.examples.is_none())
        };
        let names: BTreeSet<&str> = listed.iter().filter(is_own).map(|own| &*own.name).collect();
        let is_missing = |test: &&String| {
            // A test with cases is a module that has them.
            let inside = format!("{test}::");
            !names.contains(&***test) && !names.iter().any(|name| name.starts_with(&inside))
        };
        let seen = goal.seen.tests.iter().filter(is_missing);
        seen.map(|own| &**own).collect()
    }

    /// Adds the programs of one build. `None` when the time was over. What does not build is named.
    fn take(&mut self, built: Result<Programs, Refusal>, what: &str, until: Instant) -> Option<()> {
        match built {
            Ok(Ok(programs)) => {
                let known: BTreeSet<PathBuf> =
                    self.programs.iter().map(|own| own.path.clone()).collect();
                let new = programs.into_iter();
                self.programs
                    .extend(new.filter(|own| !known.contains(&own.path)));
            }
            _ if Instant::now() >= until => return None,
            Ok(Err(_)) | Err(_) => self.unasked.push(format!("{what} (no build)")),
        }
        Some(())
    }

    /// Builds all other tests, one part after the other. `known` are those that are asked already.
    /// `None` when the time was over.
    fn add_others(&mut self, known: &[Test], new: &mut Vec<Test>, until: Instant) -> Option<()> {
        let first = self.programs.len();
        let is_beside = |own: &Crate| own.goals.iter().any(|goal| !own.roots.contains(&goal.root));
        let mut crates = self.all.workspaces.iter().flat_map(|own| &own.crates);
        if crates.any(is_beside) {
            let built = self.programs(Part::Changed, until);
            self.take(built, "the tests below `tests`", until)?;
        }
        let mut users = self.all.workspaces.iter().flat_map(|own| &own.users);
        if users.next().is_some() {
            let built = self.programs(Part::Users, until);
            let names = self.all.workspaces.iter().flat_map(|own| &own.users);
            let names: Vec<&str> = names.map(|own| &*own.name).collect();
            let what = format!(
                "the tests of {}",
                super::words::few(names.iter().copied(), 3)
            );
            self.take(built, &what, until)?;
        }
        self.add_examples(until)?;
        new.extend(self.list(first, until));
        self.add_features(known, new, until)
    }

    fn add_examples(&mut self, until: Instant) -> Option<()> {
        for at in 0..self.all.workspaces.len() {
            let own = &self.all.workspaces[at];
            let crates = own.crates.iter().chain(&own.users);
            let crates: Vec<Crate> = crates
                .filter(|package| package.has_examples)
                .cloned()
                .collect();
            for package in crates {
                let built = self.examples(&self.all.workspaces[at], &package, until);
                let name = &package.name;
                match built {
                    Ok(Some(program)) => {
                        let broken = program
                            .examples
                            .iter()
                            .flat_map(|examples| &examples.broken);
                        let broken: Vec<String> = broken.cloned().collect();
                        self.unasked
                            .extend(broken.iter().map(|example| format!("{example} (no build)")));
                        self.programs.push(program);
                    }
                    Ok(None) => {}
                    Err(_) if Instant::now() >= until => return None,
                    Err(_) => self.unasked.push(format!(
                        "the examples in the documentation of {name} (no build)"
                    )),
                }
            }
        }
        Some(())
    }

    /// Looks for the tests that are only in the text, in a build with all features. From that build only
    /// they are asked: the others have spoken.
    fn add_features(&mut self, known: &[Test], new: &mut Vec<Test>, until: Instant) -> Option<()> {
        let all = [known, new].concat();
        let lacks = |own: &Crate| {
            own.goals
                .iter()
                .any(|goal| !self.missing(goal, &all).is_empty())
        };
        let mut programs = Vec::new();
        for space in &self.all.workspaces {
            let crates = space.crates.iter().chain(&space.users);
            for package in crates.filter(|own| own.has_features && lacks(own)) {
                let which = ["--tests", "--all-features"];
                match self.programs_of(space, &[package], &which, until) {
                    Ok(Ok(own)) => programs.extend(own),
                    _ if Instant::now() >= until => return None,
                    // The tests are named below.
                    Ok(Err(_)) | Err(_) => {}
                }
            }
        }
        let first = self.programs.len();
        self.programs.extend(programs);
        let unloaded = self.unloaded.len();
        let more = self.list(first, until);
        // The same program without the features has said so itself.
        self.unloaded.truncate(unloaded);
        for test in more {
            let root = &self.programs[test.program].root;
            let mut goals = self.goals().filter(|goal| goal.root == *root);
            let is_new = |goal: &Goal| {
                let mut own = self.missing(goal, &all).into_iter();
                own.any(|name| {
                    let rest = test.name.strip_prefix(name);
                    rest.is_some_and(|rest| rest.is_empty() || rest.starts_with("::"))
                })
            };
            if goals.any(is_new) {
                new.push(test);
            }
        }
        let asked = [known, new].concat();
        let mut left = Vec::new();
        for goal in self.goals() {
            let has_program = self.programs.iter().any(|own| own.root == goal.root);
            let missing = self.missing(goal, &asked);
            if !has_program && missing.is_empty() {
                left.push(format!("the test program {} (not built)", goal.name));
            }
            let named = missing.into_iter();
            left.extend(named.map(|own| format!("{own} in {} (not built)", goal.root.display())));
        }
        self.unasked.extend(left);
        Some(())
    }

    /// Runs the examples `own` of `program`, and gives the status of each that ended. Each notes what it
    /// reaches when there is no `mutant`.
    fn run_examples(
        &self,
        (program, examples): (&Program, &Examples),
        (tests, own): (&[Test], &[usize]),
        mutant: Option<u32>,
        until: Instant,
    ) -> (BTreeMap<usize, bool>, bool) {
        let room = self.shop.room;
        let list = room.log().join("examples");
        let line = |at: &usize| {
            let (folder, _) = examples.all.get(&tests[*at].name)?;
            Some(format!("{at} {folder}\n"))
        };
        let lines: String = own.iter().filter_map(line).collect();
        if room.put(&list, lines.as_bytes()).is_err() {
            return (BTreeMap::new(), true);
        }
        let mut command = self.start(Path::new("/bin/sh"), program);
        command.args(["-c", docs::RUN, "sh"]).arg(&examples.folder);
        if let Some(mutant) = mutant {
            command.env("HARNESS_MUTANT", mutant.to_string()).arg("");
        } else {
            command.arg(room.run());
        }
        command.arg(self.shop.threads.to_string()).arg(&list);
        let (text, status) = self.shop.test(&command, &self.scratch, until, |_| false);
        let ends = docs::ends(&text).into_iter();
        let passed = ends.filter_map(|(at, end)| {
            let (_, panics) = examples.all.get(&tests.get(at)?.name)?;
            Some((at, (end != 0) == *panics))
        });
        (passed.collect(), status.is_err())
    }

    fn reach_examples(
        &self,
        (at, examples): (usize, &Examples),
        (tests, own): (&[Test], &[usize]),
        until: Instant,
        all: &mut Reach,
    ) {
        let program = &self.programs[at];
        let (said, _) = self.run_examples((program, examples), (tests, own), None, until);
        for test in own {
            let Some(&passed) = said.get(test) else {
                all.lost.push(*test);
                continue;
            };
            all.told.push(Told {
                test: *test,
                passed,
                seconds: EXAMPLE,
            });
            let notes = self.shop.room.run().join(format!("reach-{test}"));
            let ids = notes_of(&notes).into_iter().map(|(id, _)| (id, *test));
            all.pairs.extend(ids);
        }
        // A program that an example starts without its variables.
        let rest = notes_of(&self.shop.room.run().join("reach"));
        all.outside.extend(rest.into_iter().map(|(id, _)| (id, at)));
        self.shop.room.forget(&self.shop.room.run().join("reach"));
    }

    fn attempt_examples(
        &self,
        mutant: u32,
        (tests, asked): (&[Test], &[usize]),
        (stop, until): (Stop, Instant),
        all: &mut Attempt,
    ) {
        for (at, program) in self.programs.iter().enumerate() {
            if all.end != End::Whole || (stop == Stop::AtFirst && !all.failed.is_empty()) {
                return;
            }
            let own = Self::own(at, tests, asked);
            let Some(examples) = program.examples.as_ref().filter(|_| !own.is_empty()) else {
                continue;
            };
            let of = (tests, &own[..]);
            let (said, is_late) = self.run_examples((program, examples), of, Some(mutant), until);
            for (test, passed) in &said {
                let group = if *passed {
                    &mut all.passed
                } else {
                    &mut all.failed
                };
                group.push(*test);
            }
            if is_late || said.len() < own.len() {
                all.end = End::Late;
            }
        }
    }

    /// The tests `asked` of the program at `at`.
    fn own(at: usize, tests: &[Test], asked: &[usize]) -> Vec<usize> {
        let own = asked.iter().copied();
        own.filter(|test| tests[*test].program == at).collect()
    }

    fn command(&self, program: &Program) -> Command {
        self.start(&program.path, program)
    }

    /// Starts the file `path` as Cargo starts the tests of `program`.
    fn start(&self, path: &Path, program: &Program) -> Command {
        let mut command = self.shop.tool(path);
        command
            .current_dir(&program.folder)
            .env("CARGO_MANIFEST_DIR", &program.folder)
            .env("CARGO_PKG_NAME", &program.name)
            .env("CARGO_PKG_VERSION", &program.version)
            // The times of the tests and the stop at the first failure are not stable options.
            .env("RUSTC_BOOTSTRAP", "1");
        command
    }

    /// Runs the tests `asked`, one program after the other, and hands each output to `take` with the
    /// positions of its tests. `take` says whether to go on.
    fn each_program(
        &self,
        (tests, asked): (&[Test], &[usize]),
        (stop, until): (Stop, Instant),
        set: &dyn Fn(&mut Command),
        take: Take<'_>,
    ) {
        for (at, program) in self.programs.iter().enumerate() {
            if program.examples.is_some() {
                continue;
            }
            let all = Self::own(at, tests, asked);
            if program.is_whole && !all.is_empty() {
                let mut command = self.command(program);
                set(&mut command);
                let begun = Instant::now();
                let (_, status) = self.shop.test(&command, &self.scratch, until, |_| false);
                let word = if status == Ok(0) { "ok" } else { "FAILED" };
                let seconds = begun.elapsed().as_secs_f64();
                let text = match status {
                    Ok(_) => format!("test {} ... {word} <{seconds:.3}s>", tests[all[0]].name),
                    Err(_) => String::new(),
                };
                if !take(&all, &text, status) {
                    return;
                }
                continue;
            }
            for part in all.chunks(NAMES) {
                let mut command = self.command(program);
                command
                    .args(["-Zunstable-options", "--report-time", "--exact"])
                    // With one thread a test runs in the main one, which has no name.
                    .arg(format!("--test-threads={}", self.shop.threads.max(2)));
                if stop == Stop::AtFirst {
                    command.arg("--fail-fast");
                }
                set(&mut command);
                command.args(part.iter().map(|test| &tests[*test].name));
                let is_enough = |path: &Path| stop == Stop::AtFirst && output::has_failed(path);
                let (text, status) = self.shop.test(&command, &self.scratch, until, is_enough);
                if !take(part, &text, status) {
                    return;
                }
            }
        }
    }
}

impl Program {
    /// Its name as Cargo prints it, without the mark of the build.
    fn short_name(&self) -> String {
        let name = self.path.file_name().unwrap_or_default().to_string_lossy();
        let name = name.rsplit_once('-').map_or(&*name, |(name, _)| name);
        name.to_owned()
    }

    fn file_name(&self) -> String {
        format!("the test program {}", self.short_name())
    }
}

fn cargo_failed(why: &str) -> Refusal {
    Refusal::new(
        format!("the tests do not build: {why}"),
        "make `cargo test --no-run --offline` pass first",
    )
}

/// What a program noted in the file at `path`: each mutant with the name of the thread.
fn notes_of(path: &Path) -> Vec<(u32, String)> {
    let notes = std::fs::read(path).unwrap_or_default();
    let notes = String::from_utf8_lossy(&notes);
    let notes = notes.lines().filter_map(|line| line.split_once('\t'));
    let notes = notes.filter_map(|(id, name)| Some((id.parse().ok()?, name.to_owned())));
    notes.collect()
}

/// The module of a file below `src`, with `::` behind it. Empty for the first file of a crate.
fn module_of(file: &Path) -> String {
    let mut parts: Vec<String> = file
        .with_extension("")
        .iter()
        .map(|part| part.to_string_lossy().into_owned())
        .collect();
    let is_top = |name: &String| ["mod", "lib", "main"].contains(&name.as_str());
    parts.pop_if(|name| is_top(name));
    let mut path = parts.join("::");
    if !path.is_empty() {
        path.push_str("::");
    }
    path
}

impl Suite for Rust<'_> {
    fn add_switch(&mut self, files: &mut BTreeMap<PathBuf, String>) -> Result<(), Refusal> {
        let spaces = self.all.workspaces.iter();
        let crates = spaces.flat_map(|own| &own.crates);
        let place = self.shop.switch_text();
        let switch = SWITCH.replace("@FILE@", &place);
        for root in crates.flat_map(|own| &own.roots) {
            let text = match files.get(root) {
                Some(text) => text.clone(),
                None => std::fs::read_to_string(self.shop.checkout.join(root))
                    .map_err(|error| cargo_failed(&error.to_string()))?,
            };
            files.insert(root.clone(), text + &switch);
        }
        Ok(())
    }

    fn build(&mut self, until: Instant) -> Result<Built, Refusal> {
        let failed = |error: std::io::Error| cargo_failed(&error.to_string());
        let room = self.shop.room;
        for (name, text) in [("wrap", WRAPPER), ("rustdoc", docs::WRAPPER)] {
            let path = room.build().join(name);
            room.put_script(&path, text).map_err(failed)?;
        }
        for folder in &self.scratch {
            room.folder_at(folder).map_err(failed)?;
        }
        for own in &self.all.workspaces {
            seed::take(&own.built, room, &own.members);
            self.lock(own, until)?;
        }
        Ok(match self.programs(Part::Product, until)? {
            Ok(programs) => {
                self.programs = programs;
                Built::Ready
            }
            Err(places) => Built::Refused(places),
        })
    }

    fn tests(&mut self, until: Instant) -> Result<Vec<Test>, Refusal> {
        self.known = self.list(0, until);
        Ok(self.known.clone())
    }

    fn more(&mut self, until: Instant) -> More {
        let last = self.shop.room.note(MORE).and_then(|text| text.parse().ok());
        let left = until.saturating_duration_since(Instant::now());
        let mut more = More::default();
        if last.is_some_and(|last: u64| last > left.as_secs()) {
            // Not twice: what the last builds left behind can make the next one short enough.
            self.shop.room.drop_note(MORE);
            more.is_late = true;
            return more;
        }
        let begun = Instant::now();
        let first = self.programs.len();
        // Only the programs up to here are known, so the last test of them is enough.
        let known = std::mem::take(&mut self.known);
        let is_whole = self.add_others(&known, &mut more.tests, until).is_some();
        if !is_whole && more.tests.is_empty() {
            // Those that were built in time still say something.
            more.tests = self.list(first, until);
        }
        more.is_late = !is_whole || self.is_cut || Instant::now() >= until;
        let seconds = begun.elapsed().as_secs() * if more.is_late { 2 } else { 1 };
        self.shop.room.keep_note(MORE, &seconds.to_string());
        more
    }

    fn unasked(&self) -> Vec<String> {
        self.unasked.clone()
    }

    fn names(&self) -> BTreeSet<String> {
        let spaces = self.all.workspaces.iter();
        let crates = spaces.flat_map(|own| own.crates.iter().chain(&own.users));
        crates.flat_map(|own| own.names.iter().cloned()).collect()
    }

    fn marks(&self, places: &[&Numbered]) -> Marks {
        let mut marks = Marks::default();
        for place in places {
            let spaces = self.all.workspaces.iter();
            let crates = spaces.flat_map(|own| &own.crates);
            let near = crates.filter(|own| place.path.starts_with(&own.folder));
            let own = near.max_by_key(|own| own.folder.as_os_str().len());
            let Some(own) = own else { continue };
            if own.is_conditional(&place.path, place.place.line) {
                marks.conditional.insert(place.id);
            }
            if self.all.at_build.contains(&own.folder) {
                marks.at_build.insert(place.id);
            }
        }
        marks
    }

    fn set_localhost(&self, to: Localhost) -> bool {
        self.shop.set_localhost(to)
    }

    fn code(&self, path: &Path, until: Instant) -> Option<String> {
        let spaces = self.all.workspaces.iter();
        let all = spaces.flat_map(|space| space.crates.iter().map(move |own| (space, own)));
        let near = all.filter(|(_, package)| path.starts_with(&package.folder));
        let (space, own) = near.max_by_key(|(_, package)| package.folder.as_os_str().len())?;
        self.lock(space, until).ok()?;
        let file = self.shop.room.build().join("code.s");
        self.shop.room.forget(&file);
        let mut emit = std::ffi::OsString::from("--emit=asm=");
        emit.push(&file);
        let mut cargo = self.shop.tool("cargo");
        cargo
            .current_dir(self.shop.room.tree().join(&space.folder))
            .env(
                "RUSTC_WORKSPACE_WRAPPER",
                self.shop.room.build().join("wrap"),
            )
            .args(["rustc", "--offline", "--locked", "--lib", "-p"])
            .arg(own.spec(&self.shop.room.tree()))
            .arg("--")
            .arg(emit)
            .args(["-Copt-level=2", "-Ccodegen-units=1", "-Cdebuginfo=0"])
            // Else a small function has no code of its own.
            .arg("-Clink-dead-code");
        let ended = self.shop.build(&cargo, &[], until).ok()?;
        let text = std::fs::read_to_string(&file).ok()?;
        (ended.status == 0).then_some(text)
    }

    fn unloaded(&self) -> Vec<String> {
        self.unloaded.clone()
    }

    fn is_near(&self, test: &Test) -> bool {
        self.near.iter().any(|near| {
            let rest = test.name.strip_prefix(near.as_str());
            rest.is_some_and(|rest| !near.is_empty() || rest.starts_with("tests::"))
        })
    }

    fn reach(&self, tests: &[Test], asked: &[usize], until: Instant) -> Reach {
        let file = self.shop.room.run().join("reach");
        let mut all = Reach::default();
        if self.shop.ready(0, Some(&file)).is_err() {
            all.lost.extend(asked);
            return all;
        }
        let set = |command: &mut Command| {
            command.env("HARNESS_REACH", &file);
        };
        self.each_program(
            (tests, asked),
            (Stop::AtEnd, until),
            &set,
            &mut |own, text, _status| {
                let program = own.first().map_or(0, |test| tests[*test].program);
                let place: BTreeMap<&str, usize> = own
                    .iter()
                    .map(|test| (tests[*test].name.as_str(), *test))
                    .collect();
                let mut open: BTreeSet<usize> = own.iter().copied().collect();
                for (name, said, seconds) in output::results(text) {
                    let Some(&test) = place.get(name) else {
                        continue;
                    };
                    open.remove(&test);
                    match said {
                        Some(passed) => all.told.push(Told {
                            test,
                            passed,
                            seconds,
                        }),
                        None => all.ignored.push(test),
                    }
                }
                // The list has them by name, and so they start.
                all.lost.extend(open);
                let notes = notes_of(&file);
                self.shop.room.forget(&file);
                for (id, name) in notes {
                    match place.get(&*name) {
                        Some(test) => all.pairs.push((id, *test)),
                        // A thread of its own, or a program that a test has started.
                        None => all.outside.push((id, program)),
                    }
                }
                true
            },
        );
        for (at, program) in self.programs.iter().enumerate() {
            let own = Self::own(at, tests, asked);
            if let Some(examples) = program.examples.as_ref().filter(|_| !own.is_empty()) {
                self.reach_examples((at, examples), (tests, &own), until, &mut all);
            }
        }
        all
    }

    fn attempt(
        &self,
        mutant: u32,
        (tests, asked): (&[Test], &[usize]),
        stop: Stop,
        until: Instant,
    ) -> Attempt {
        let mut all = Attempt {
            passed: Vec::new(),
            failed: Vec::new(),
            end: End::Whole,
        };
        if self.shop.ready(mutant, None).is_err() {
            all.end = End::Late;
            return all;
        }
        let set = |command: &mut Command| {
            command.env("HARNESS_MUTANT", mutant.to_string());
        };
        self.each_program(
            (tests, asked),
            (stop, until),
            &set,
            &mut |own, text, status| {
                let said: BTreeMap<&str, bool> = output::results(text)
                    .filter_map(|(name, said, _)| Some((name, said?)))
                    .collect();
                let before = all.failed.len();
                let mut silent = 0;
                for test in own {
                    match said.get(tests[*test].name.as_str()) {
                        Some(true) => all.passed.push(*test),
                        Some(false) => all.failed.push(*test),
                        None => silent += 1,
                    }
                }
                let has_failed = all.failed.len() > before;
                match status {
                    Err(_) => all.end = End::Late,
                    // A program that ends early on purpose has not said that all is well.
                    Ok(_) if !has_failed && silent > 0 => all.end = End::Broke,
                    Ok(_) => {}
                }
                all.end == End::Whole && (stop == Stop::AtEnd || !has_failed)
            },
        );
        self.attempt_examples(mutant, (tests, asked), (stop, until), &mut all);
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_has_the_module_of_its_path() {
        let of = |path: &str| module_of(Path::new(path));
        assert_eq!(of("a/b.rs"), "a::b::");
        assert_eq!(of("a/mod.rs"), "a::");
        assert_eq!(of("lib.rs"), "");
    }

    #[test]
    fn a_program_that_got_no_time_is_not_one_that_does_not_load() {
        let fixture = crate::fixture::Fixture::new("mutants_rust_no_time");
        let checkout = fixture.root().to_path_buf();
        let soon = Instant::now() + Duration::from_secs(60);
        let room =
            super::super::room::Room::open(&checkout.join("rooms"), &checkout, soon).unwrap();
        let shop = Shop {
            room: &room,
            sandbox: &super::super::sandbox::Sandbox::new(room.folder()),
            checkout: &checkout,
            tools: &checkout,
            threads: 1,
            is_full: false.into(),
        };
        let program = Program {
            path: "/bin/not-there".into(),
            folder: checkout.clone(),
            name: "a".to_owned(),
            version: String::new(),
            root: "src/lib.rs".into(),
            is_whole: false,
            examples: None,
        };
        let of = |until: Instant| {
            let mut own = Rust {
                shop: &shop,
                all: Packages {
                    workspaces: Vec::new(),
                    at_build: BTreeSet::new(),
                    unasked: Vec::new(),
                },
                near: Vec::new(),
                programs: vec![program.clone()],
                known: Vec::new(),
                scratch: Vec::new(),
                unloaded: Vec::new(),
                unasked: Vec::new(),
                is_cut: false,
            };
            own.list(0, until);
            (own.unloaded.len(), own.is_cut)
        };
        assert_eq!(of(Instant::now()), (0, true));
        assert_eq!(of(soon), (1, false));
    }
}
