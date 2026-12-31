//! The tests of Go: the switch is a file in each changed package, and each test starts on its own to
//! show what it reaches.
//!
//! The tests of each package that uses a changed one or can start a program are asked too, also in
//! another module of the checkout. A test file that `go` leaves out, such as one behind a build tag, is
//! named.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

use super::Refusal;
use super::list::Numbered;
use super::sandbox::Localhost;
use super::shop::Shop;
use super::strays;
use super::suite::{Attempt, Built, End, Marks, More, Reach, Stop, Suite, Test, Told};
use crate::engine::answer::Reason;

mod output;
mod packages;

use output::Word;
use packages::{FORMAT, LOADED, Package, may_start, names_in, needs_tag, package, starting, users};

const SWITCH: &str = include_str!("go/switch.go.txt");
const EACH: &str = include_str!("go/each.sh");

/// The file of the switch in a package.
const FILE: &str = "zz_harness.go";

/// The most names of tests in one pattern. A system has a limit for an argument.
const NAMES: usize = 1_000;

/// A built test program.
#[derive(Clone, Debug)]
struct Program {
    file: PathBuf,
    /// The folder of its package, in which `go test` starts it.
    folder: PathBuf,
    package: String,
    /// Its package is a changed one.
    is_near: bool,
}

/// The test program, or where the compiler refused the text.
type Compiled = Result<PathBuf, Vec<(PathBuf, usize)>>;

/// The tests of the changed packages.
#[derive(Debug)]
pub(super) struct Go<'a> {
    shop: &'a Shop<'a>,
    /// The changed folders, each with the folder of its `go.mod`. Relative to the checkout.
    folders: BTreeMap<PathBuf, PathBuf>,
    /// The other modules that can use a changed one. Relative to the checkout.
    others: Vec<PathBuf>,
    /// The folders of all other modules. Relative to the checkout.
    strangers: BTreeSet<PathBuf>,
    /// All files of Go, relative to the checkout.
    files: Vec<PathBuf>,
    programs: Vec<Program>,
    /// All packages that are known.
    packages: Vec<Package>,
    /// The packages whose test program does not list its tests.
    unloaded: Vec<String>,
    /// Tests that nobody asks, each with the reason.
    unasked: Vec<String>,
    /// The programs whose notes a test has deleted.
    wiped: RefCell<BTreeSet<String>>,
}

impl<'a> Go<'a> {
    /// The packages of the changed `files` among all files of the project.
    ///
    /// # Errors
    ///
    /// When a file is in no module.
    pub(super) fn new(
        shop: &'a Shop<'a>,
        files: &[PathBuf],
        all: &BTreeSet<PathBuf>,
    ) -> Result<Self, Refusal> {
        let mut folders = BTreeMap::new();
        for file in files {
            let mut above = file.ancestors().skip(1);
            let module = above.find(|own| shop.checkout.join(own).join("go.mod").is_file());
            let module = module.ok_or_else(|| {
                let why = format!("no go.mod above {}", file.display());
                Refusal::new(why, "add the file to a module")
            })?;
            let folder = file.parent().unwrap_or(Path::new(""));
            folders.insert(folder.to_path_buf(), module.to_path_buf());
        }
        let changed: BTreeSet<PathBuf> = folders.values().cloned().collect();
        let is_go = |file: &&PathBuf| file.extension().is_some_and(|own| own == "go");
        let others = packages::others(shop.checkout, &changed, all);
        let modules = all.iter().filter(|file| file.ends_with("go.mod"));
        let modules = modules.filter_map(|file| file.parent());
        let is_strange =
            |own: &&Path| !changed.contains(*own) && !others.iter().any(|at| at == own);
        Ok(Self {
            shop,
            folders,
            strangers: modules.filter(is_strange).map(Path::to_path_buf).collect(),
            others,
            files: all.iter().filter(is_go).cloned().collect(),
            packages: Vec::new(),
            unasked: Vec::new(),
            wiped: RefCell::default(),
            programs: Vec::new(),
            unloaded: Vec::new(),
        })
    }

    /// All packages of `module`.
    fn packages(&self, module: &Path, until: Instant) -> Result<Vec<Package>, Refusal> {
        let mut go = self.shop.tool("go");
        go.current_dir(self.shop.room.tree().join(module))
            .args(["list", "-e", "-f", FORMAT, "./..."]);
        let ended = self.shop.build(&go, &[], until);
        let ended = ended.map_err(|reason| go_failed(reason.text()))?;
        if ended.status != 0 {
            return Err(go_failed(&output::last_line(&ended.text)));
        }
        let mut all: Vec<Package> = ended.text.lines().filter_map(package).collect();
        let mut ask = self.shop.tool("go");
        ask.current_dir(self.shop.room.tree().join(module))
            .args(["list", "-e", "-test", "-f", LOADED, "./..."]);
        let loaded = self.shop.build(&ask, &[], until).ok();
        let loaded = loaded.filter(|loaded| loaded.status == 0);
        let known = loaded.as_ref().map(|loaded| starting(&loaded.text));
        for own in &mut all {
            // Without an answer any test can.
            own.can_start = known
                .as_ref()
                .is_none_or(|known| known.contains(&*own.path));
        }
        Ok(all)
    }

    /// Builds the tests of `package`: the program, or where the compiler refused the text.
    fn program(
        &self,
        package: &Package,
        number: usize,
        until: Instant,
    ) -> Result<Compiled, Refusal> {
        let file = self.shop.room.build().join(format!("go-{number}.test"));
        let mut go = self.shop.tool("go");
        go.current_dir(&package.folder)
            // `-e` names each wrong place and not only the first ten.
            .args(["test", "-c", "-vet=off", "-gcflags=-e", "-o"])
            .arg(&file)
            .arg(".");
        let ended = self.shop.build(&go, &[], until);
        let ended = ended.map_err(|reason| {
            if reason == Reason::Deadline {
                let help = "run it again: what is built stays, so the next build is short";
                return Refusal::new("the build took all the time", help);
            }
            go_failed(reason.text())
        })?;
        if ended.status == 0 {
            return Ok(Ok(file));
        }
        let tree = self.shop.room.tree();
        let places = output::errors(&ended.text).into_iter();
        let places = places.filter_map(|(path, line, column)| {
            let full = package.folder.join(path);
            let text = std::fs::read_to_string(&full).ok()?;
            let above = text.split_inclusive('\n').take(line.saturating_sub(1));
            let byte = above.map(str::len).sum::<usize>() + column.saturating_sub(1);
            // `go` writes `../b/x.go` for a file of another package.
            let real = full.canonicalize().ok()?;
            Some((real.strip_prefix(&tree).ok()?.to_path_buf(), byte))
        });
        let places: Vec<_> = places.collect();
        if places.is_empty() {
            return Err(go_failed(&output::last_line(&ended.text)));
        }
        Ok(Err(places))
    }

    fn command(&self, program: &Program) -> Command {
        let mut command = self.shop.tool(&program.file);
        command.current_dir(&program.folder);
        command
    }

    /// The tests in the programs from `first` on.
    fn list(&mut self, first: usize, until: Instant) -> Vec<Test> {
        let mut all = Vec::new();
        for (at, program) in self.programs.iter().enumerate().skip(first) {
            let mut command = self.command(program);
            command.args(["-test.list", "^(Test|Example|Fuzz)"]);
            let (text, status) = self.shop.test(&command, &[], until, |_| false);
            if status != Ok(0) {
                self.unloaded.push(program.package.clone());
                continue;
            }
            let is_test = |name: &&str| {
                let begins = ["Test", "Example", "Fuzz"];
                begins.iter().any(|begin| name.starts_with(begin))
                    && name.chars().all(|own| own.is_alphanumeric() || own == '_')
            };
            let listed: BTreeSet<&str> = text.lines().filter(is_test).collect();
            let own = self.packages.iter().find(|own| own.path == program.package);
            for file in own.into_iter().flat_map(|own| &own.tests) {
                let code = std::fs::read_to_string(program.folder.join(file)).unwrap_or_default();
                let left = names_in(&code).filter(|name| !listed.contains(name));
                // `TestMain` can choose another set of tests, or start none.
                self.unasked.extend(left.map(|name| {
                    format!("{}.{name} (its program does not list it)", program.package)
                }));
            }
            all.extend(listed.into_iter().map(|name| Test {
                program: at,
                name: format!("{}.{name}", program.package),
            }));
        }
        all
    }

    /// Adds the packages of the other modules, as far as they load the copy and not another version.
    /// `None` when the time was over.
    fn add_others(&mut self, until: Instant) -> Option<()> {
        for module in std::mem::take(&mut self.others) {
            match self.packages(&module, until) {
                Ok(found) => {
                    let known: BTreeSet<PathBuf> =
                        self.packages.iter().map(|own| own.folder.clone()).collect();
                    let new = found.into_iter().filter(|own| !known.contains(&own.folder));
                    self.packages.extend(new);
                }
                _ if Instant::now() >= until => return None,
                Err(_) => self.unasked.push(format!(
                    "the tests in {} (go does not read it)",
                    module.display()
                )),
            }
        }
        Some(())
    }

    /// The changed packages.
    fn changed(&self) -> Vec<&Package> {
        let tree = self.shop.room.tree();
        let is_changed = |own: &&Package| {
            let folder = own.folder.strip_prefix(&tree);
            folder.is_ok_and(|folder| self.folders.contains_key(folder))
        };
        self.packages.iter().filter(is_changed).collect()
    }

    /// The files that `go` leaves out here and that another build or run asks: tests of `using` or such
    /// that load or start one of them, and code of these behind a tag.
    fn left_out(&self, using: &BTreeSet<&str>) -> Vec<String> {
        let tree = self.shop.room.tree();
        let programs = self.names();
        let mut all = Vec::new();
        for file in &self.files {
            let is_data = file.iter().any(|part| {
                let part = part.to_string_lossy();
                part.starts_with(['_', '.']) || ["testdata", "vendor"].contains(&&*part)
            });
            let (Some(folder), Some(name)) = (file.parent(), file.file_name()) else {
                continue;
            };
            let name = name.to_string_lossy();
            let folder = tree.join(folder);
            let own = self.packages.iter().find(|own| own.folder == folder);
            let is_built = |at: &Package| at.tests.contains(&*name) || at.files.contains(&*name);
            if is_data || own.is_some_and(is_built) {
                continue;
            }
            let is_test = name.ends_with("_test.go");
            let is_user = own.is_some_and(|own| using.contains(&*own.path));
            let text = std::fs::read_to_string(tree.join(file)).unwrap_or_default();
            let loads = using
                .iter()
                .any(|path| text.contains(&format!("\"{path}\"")));
            let mut above = file.ancestors().skip(1);
            let module = above.find(|at| self.shop.checkout.join(at).join("go.mod").is_file());
            let why = if module.is_some_and(|at| self.strangers.contains(at)) {
                let does_start = programs.iter().any(|it| strays::starts(&text, it, "go"));
                (is_test && does_start).then_some("it is in a module of its own")
            } else if is_test {
                (loads || is_user || may_start(&text)).then_some("not for this build")
            } else {
                (is_user && needs_tag(&text)).then_some("it needs a build tag")
            };
            all.extend(why.map(|why| format!("{} ({why})", file.display())));
        }
        all
    }

    /// The tests `asked` of each program.
    fn parts(&self, tests: &[Test], asked: &[usize]) -> Vec<(&Program, Vec<usize>)> {
        let all = self.programs.iter().enumerate().map(|(at, program)| {
            let own = asked.iter().copied();
            let own = own.filter(|test| tests[*test].program == at);
            (program, own.collect::<Vec<_>>())
        });
        all.filter(|(_, own)| !own.is_empty()).collect()
    }
}

fn go_failed(why: &str) -> Refusal {
    Refusal::new(
        format!("the tests do not build: {why}"),
        "make `go test -c` pass first in each changed package",
    )
}

/// The name of the function of a test, without its package.
fn function(test: &Test) -> &str {
    test.name.rsplit('.').next().unwrap_or(&test.name)
}

impl Suite for Go<'_> {
    fn add_switch(&mut self, files: &mut BTreeMap<PathBuf, String>) -> Result<(), Refusal> {
        let place = self.shop.switch_text();
        for folder in self.folders.keys() {
            let mut own = files.iter().filter(|(path, _)| {
                path.parent() == Some(folder) && path.file_name() != Some(FILE.as_ref())
            });
            let name = own.find_map(|(_, text)| {
                let mut lines = text.lines();
                lines.find_map(|line| line.strip_prefix("package "))
            });
            // Without a mutant in the folder nobody asks for the switch.
            if let Some(name) = name.and_then(|name| name.split_whitespace().next()) {
                let switch = SWITCH.replace("@FILE@", &place);
                let text = format!("package {name}\n{switch}");
                files.insert(folder.join(FILE), text);
            }
        }
        Ok(())
    }

    fn build(&mut self, until: Instant) -> Result<Built, Refusal> {
        let modules: BTreeSet<&PathBuf> = self.folders.values().collect();
        let mut all = Vec::new();
        for module in modules {
            all.extend(self.packages(module, until)?);
        }
        self.packages = all;
        let changed = self.changed();
        let mut programs = Vec::new();
        let mut refused = Vec::new();
        for package in &changed {
            // One without tests is built too: only so is it known what the compiler refuses.
            match self.program(package, programs.len(), until)? {
                Ok(file) if !package.tests.is_empty() => programs.push(Program {
                    file,
                    folder: package.folder.clone(),
                    package: package.path.clone(),
                    is_near: true,
                }),
                Ok(_) => {}
                Err(places) => refused.extend(places),
            }
        }
        if !refused.is_empty() {
            return Ok(Built::Refused(refused));
        }
        self.programs = programs;
        Ok(Built::Ready)
    }

    fn tests(&mut self, until: Instant) -> Result<Vec<Test>, Refusal> {
        Ok(self.list(0, until))
    }

    fn more(&mut self, until: Instant) -> More {
        let mut more = More {
            is_late: self.add_others(until).is_none(),
            ..More::default()
        };
        let changed: BTreeSet<&str> = self.changed().iter().map(|own| &*own.path).collect();
        let (using, users) = users(&self.packages, &changed);
        let left_out = self.left_out(&using);
        let first = self.programs.len();
        for package in users {
            match self.program(&package, self.programs.len(), until) {
                Ok(Ok(file)) => self.programs.push(Program {
                    file,
                    folder: package.folder,
                    package: package.path,
                    is_near: false,
                }),
                _ if Instant::now() >= until => {
                    more.is_late = true;
                    break;
                }
                Ok(Err(_)) | Err(_) => self
                    .unasked
                    .push(format!("the tests of {} (no build)", package.path)),
            }
        }
        self.unasked.extend(left_out);
        more.tests = self.list(first, until);
        more
    }

    fn unasked(&self) -> Vec<String> {
        let wiped = self.wiped.borrow();
        self.unasked.iter().chain(wiped.iter()).cloned().collect()
    }

    fn names(&self) -> BTreeSet<String> {
        let changed: BTreeSet<&str> = self.changed().iter().map(|own| &*own.path).collect();
        let (using, _) = users(&self.packages, &changed);
        let programs = self.packages.iter().filter(|own| own.is_program);
        let programs = programs.filter(|own| using.contains(&*own.path));
        let name = |own: &Package| own.path.rsplit('/').next().unwrap_or_default().to_owned();
        programs.map(name).collect()
    }

    fn marks(&self, places: &[&Numbered]) -> Marks {
        let tree = self.shop.room.tree();
        let is_built = |path: &Path| {
            let folder = tree.join(path.parent().unwrap_or(path));
            let own = self.packages.iter().find(|own| own.folder == folder);
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            own.is_some_and(|own| own.files.iter().any(|file| *file == name))
        };
        let out = places.iter().filter(|own| !is_built(&own.path));
        Marks {
            conditional: out.map(|own| own.id).collect(),
            ..Marks::default()
        }
    }

    fn set_localhost(&self, to: Localhost) -> bool {
        self.shop.set_localhost(to)
    }

    fn code(&self, path: &Path, until: Instant) -> Option<String> {
        let mut go = self.shop.tool("go");
        go.current_dir(self.shop.room.tree().join(path.parent()?))
            .args(["build", "-gcflags=-S", "-o"])
            .arg(self.shop.room.build().join("go-code"))
            .arg(".");
        let ended = self.shop.build(&go, &[], until).ok()?;
        (ended.status == 0).then_some(ended.text)
    }

    fn unloaded(&self) -> Vec<String> {
        self.unloaded.clone()
    }

    fn is_near(&self, test: &Test) -> bool {
        self.programs[test.program].is_near
    }

    fn reach(&self, tests: &[Test], asked: &[usize], until: Instant) -> Reach {
        let mut all = Reach::default();
        let run = self.shop.room.run();
        if self.shop.ready(0, None).is_err() {
            all.lost.extend(asked);
            return all;
        }
        for (program, own) in self.parts(tests, asked) {
            let names = own.iter().map(|test| (test, function(&tests[*test])));
            let list: Vec<String> = names.map(|(at, name)| format!("{at} {name}\n")).collect();
            // The log is a folder in which no test writes.
            let file = self.shop.room.log().join("tests");
            if self.shop.room.put(&file, list.concat().as_bytes()).is_err() {
                all.lost.extend(own);
                continue;
            }
            let mut command = self.shop.tool("/bin/sh");
            command.current_dir(&program.folder);
            command.args(["-c", EACH, "sh"]).arg(&run);
            command.arg(&program.file).arg(&file);
            let (text, _) = self.shop.test(&command, &[], until, |_| false);
            let said = output::each(&text);
            for test in own {
                let word = said.get(&test);
                match word {
                    None => all.lost.push(test),
                    Some((Word::Skipped, _)) => all.ignored.push(test),
                    Some((word, seconds)) => {
                        all.partly.extend((*word == Word::Partly).then_some(test));
                        all.told.push(Told {
                            test,
                            passed: *word != Word::Failed,
                            seconds: *seconds,
                        });
                    }
                }
                let notes = std::fs::read_to_string(run.join(format!("reach-{test}")));
                let ids = notes.unwrap_or_default();
                let ids = ids.lines().filter_map(|id| id.parse().ok());
                if word.is_some() {
                    all.pairs.extend(ids.map(|id| (id, test)));
                }
            }
            if !self.shop.has_notes() {
                let what = format!(
                    "what {} reaches (a test deletes the notes)",
                    program.package
                );
                self.wiped.borrow_mut().insert(what);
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
        for (program, own) in self.parts(tests, asked) {
            for part in own.chunks(NAMES) {
                let names: Vec<&str> = part.iter().map(|test| function(&tests[*test])).collect();
                let mut command = self.command(program);
                command
                    .env("HARNESS_MUTANT", mutant.to_string())
                    .args(["-test.v", "-test.timeout=0"])
                    .arg(format!("-test.run=^({})$", names.join("|")));
                if stop == Stop::AtFirst {
                    command.arg("-test.failfast");
                }
                let (text, status) = self.shop.test(&command, &[], until, |_| false);
                let said = output::words(&text);
                let mut open = 0;
                for (test, name) in part.iter().zip(&names) {
                    match said.get(name) {
                        Some((Word::Failed, _)) => all.failed.push(*test),
                        Some(_) => all.passed.push(*test),
                        None => open += 1,
                    }
                }
                all.end = match status {
                    Err(_) => End::Late,
                    Ok(status) if (status != 0 || open > 0) && all.failed.is_empty() => End::Broke,
                    Ok(_) => End::Whole,
                };
                if all.end != End::Whole || (stop == Stop::AtFirst && !all.failed.is_empty()) {
                    return all;
                }
            }
        }
        all
    }
}
