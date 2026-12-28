//! The tests of Go: the switch is a file in each changed package, and each test starts on its own to
//! show what it reaches.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

use super::Refusal;
use super::shop::Shop;
use super::suite::{Attempt, Built, End, Reach, Stop, Suite, Test, Told};
use crate::engine::answer::Reason;

mod output;

use output::Word;

const SWITCH: &str = include_str!("go/switch.go.txt");
const EACH: &str = include_str!("go/each.sh");

/// The file of the switch in a package.
const FILE: &str = "zz_harness.go";

/// The most names of tests in one pattern. A system has a limit for an argument.
const NAMES: usize = 1_000;

/// What `go list` says about a package.
const FORMAT: &str = "{{.ImportPath}}\t{{.Dir}}\t{{len .TestGoFiles}}\t{{len .XTestGoFiles}}\t\
                      {{join .Deps \" \"}}\t{{join .TestImports \" \"}} {{join .XTestImports \" \"}}";

/// A package of a changed module.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Package {
    path: String,
    folder: PathBuf,
    has_tests: bool,
    deps: BTreeSet<String>,
    tested_with: BTreeSet<String>,
}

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
    programs: Vec<Program>,
    /// Packages that use a changed one.
    users: Vec<Package>,
    /// The packages whose test program does not list its tests.
    unloaded: Vec<String>,
}

impl<'a> Go<'a> {
    /// The packages of the changed `files`.
    ///
    /// # Errors
    ///
    /// When a file is in no module.
    pub(super) fn new(shop: &'a Shop<'a>, files: &[PathBuf]) -> Result<Self, Refusal> {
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
        Ok(Self {
            shop,
            folders,
            programs: Vec::new(),
            users: Vec::new(),
            unloaded: Vec::new(),
        })
    }

    /// All packages of the changed modules.
    fn packages(&self, until: Instant) -> Result<Vec<Package>, Refusal> {
        let modules: BTreeSet<&PathBuf> = self.folders.values().collect();
        let mut all = Vec::new();
        for module in modules {
            let mut go = self.shop.tool("go");
            go.current_dir(self.shop.room.tree().join(module))
                .args(["list", "-e", "-f", FORMAT, "./..."]);
            let ended = self.shop.build(&go, &[], until);
            let ended = ended.map_err(|reason| go_failed(reason.text()))?;
            if ended.status != 0 {
                return Err(go_failed(&output::last_line(&ended.text)));
            }
            all.extend(ended.text.lines().filter_map(package));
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
            all.extend(text.lines().filter(is_test).map(|name| Test {
                program: at,
                name: format!("{}.{name}", program.package),
            }));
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

fn package(line: &str) -> Option<Package> {
    let parts: Vec<&str> = line.split('\t').collect();
    let [path, folder, inside, outside, deps, tested_with] = parts[..] else {
        return None;
    };
    let names = |text: &str| text.split_whitespace().map(str::to_owned).collect();
    Some(Package {
        path: path.to_owned(),
        folder: PathBuf::from(folder),
        has_tests: [inside, outside] != ["0", "0"],
        deps: names(deps),
        tested_with: names(tested_with),
    })
}

/// The packages with tests that run code of a `changed` one, without the changed ones themselves.
fn users(all: &[Package], changed: &BTreeSet<&str>) -> Vec<Package> {
    let uses = |own: &Package| own.deps.iter().any(|name| changed.contains(&**name));
    let using = all.iter().filter(|own| uses(own));
    let using: BTreeSet<&str> = using.map(|own| &*own.path).collect();
    let is_user = |own: &&Package| {
        let tests = own.tested_with.iter();
        let mut tests = tests.map(|name| &**name);
        let is_changed = changed.contains(&*own.path);
        let touches = |name: &str| changed.contains(name) || using.contains(name);
        own.has_tests && !is_changed && (using.contains(&*own.path) || tests.any(touches))
    };
    all.iter().filter(is_user).cloned().collect()
}

/// The name of the function of a test, without its package.
fn function(test: &Test) -> &str {
    test.name.rsplit('.').next().unwrap_or(&test.name)
}

impl Suite for Go<'_> {
    fn add_switch(&mut self, files: &mut BTreeMap<PathBuf, String>) -> Result<(), Refusal> {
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
                let text = format!("package {name}\n{SWITCH}");
                files.insert(folder.join(FILE), text);
            }
        }
        Ok(())
    }

    fn build(&mut self, until: Instant) -> Result<Built, Refusal> {
        let all = self.packages(until)?;
        let tree = self.shop.room.tree();
        let is_changed = |own: &&Package| {
            let folder = own.folder.strip_prefix(&tree);
            folder.is_ok_and(|folder| self.folders.contains_key(folder))
        };
        let changed: Vec<&Package> = all.iter().filter(is_changed).collect();
        let names: BTreeSet<&str> = changed.iter().map(|own| &*own.path).collect();
        let mut programs = Vec::new();
        let mut refused = Vec::new();
        for package in &changed {
            // One without tests is built too: only so is it known what the compiler refuses.
            match self.program(package, programs.len(), until)? {
                Ok(file) if package.has_tests => programs.push(Program {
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
        self.users = users(&all, &names);
        self.programs = programs;
        Ok(Built::Ready)
    }

    fn tests(&mut self, until: Instant) -> Result<Vec<Test>, Refusal> {
        Ok(self.list(0, until))
    }

    fn more(&mut self, until: Instant) -> Option<Vec<Test>> {
        if self.users.is_empty() {
            return None;
        }
        let first = self.programs.len();
        for package in std::mem::take(&mut self.users) {
            // When one is missing, it is not known which tests run a mutant.
            let Ok(Ok(file)) = self.program(&package, self.programs.len(), until) else {
                self.programs.truncate(first);
                return Some(Vec::new());
            };
            self.programs.push(Program {
                file,
                folder: package.folder,
                package: package.path,
                is_near: false,
            });
        }
        Some(self.list(first, until))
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
        for (program, own) in self.parts(tests, asked) {
            let names = own.iter().map(|test| (test, function(&tests[*test])));
            let list: Vec<String> = names.map(|(at, name)| format!("{at} {name}\n")).collect();
            // The log is a folder in which no test writes.
            let file = self.shop.room.log().join("tests");
            if std::fs::write(&file, list.concat()).is_err() {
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
                    Some((word, seconds)) => all.told.push(Told {
                        test,
                        passed: *word == Word::Passed,
                        seconds: *seconds,
                    }),
                }
                let notes = std::fs::read_to_string(run.join(format!("reach-{test}")));
                let ids = notes.unwrap_or_default();
                let ids = ids.lines().filter_map(|id| id.parse().ok());
                if word.is_some() {
                    all.pairs.extend(ids.map(|id| (id, test)));
                }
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
        if self.shop.room.clean().is_err() {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_users_of_a_changed_package_have_tests_that_run_it() {
        let lines = [
            "m/a\t/r/a\t1\t0\tfmt\t testing",
            "m/b\t/r/b\t1\t0\tm/a fmt\ttesting ",
            "m/c\t/r/c\t0\t1\tfmt\t m/b",
            "m/d\t/r/d\t0\t0\tm/a\t ",
            "m/e\t/r/e\t1\t0\tfmt\t testing",
        ];
        let all: Vec<Package> = lines.iter().filter_map(|line| package(line)).collect();
        assert_eq!(all.len(), lines.len());
        let users = users(&all, &BTreeSet::from(["m/a"]));
        let names: Vec<&str> = users.iter().map(|own| &*own.path).collect();
        assert_eq!(names, ["m/b", "m/c"]);
    }
}
