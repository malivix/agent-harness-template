//! The tests of Rust: the switch is a module in each crate of a changed package, and the name of the
//! thread says which test runs.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use cargo_metadata::{MetadataCommand, Package, Target, TargetKind};

use super::Refusal;
use super::shop::Shop;
use super::suite::{Attempt, Built, End, Reach, Stop, Suite, Test, Told};
use crate::engine::answer::Reason;

mod output;
mod seed;

const SWITCH: &str = include_str!("rust/switch.rs.txt");

/// Lints do not matter here, and one that forbids something would stop the build. Cargo runs it only
/// for the packages of the project, so those from outside stay as they were built.
const WRAPPER: &str = "#!/bin/sh\nexec \"$@\" --cap-lints allow\n";

/// The most arguments with names of tests for one program. A system has a limit for all of them.
const NAMES: usize = 4_000;

/// The note about how long the programs below `tests/` take to build.
const MORE: &str = "more-seconds";

/// The tests beside the code, those of the library aside: not each package has one.
const PRODUCT: &[&str] = &["--bins"];

/// A changed package.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Crate {
    name: String,
    version: String,
    /// The folder of its manifest, relative to the checkout.
    folder: PathBuf,
    /// The first file of its library and of each program, relative to the checkout.
    roots: Vec<PathBuf>,
    /// Some packages hold only programs.
    has_library: bool,
}

/// Packages with one `Cargo.lock`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Workspace {
    /// Its folder, relative to the checkout.
    folder: PathBuf,
    crates: Vec<Crate>,
    /// The names of all packages in it.
    members: BTreeSet<String>,
    /// Where the project itself builds.
    built: PathBuf,
}

/// A program with tests.
#[derive(Clone, Debug)]
struct Program {
    path: PathBuf,
    /// The folder in which Cargo would start it.
    folder: PathBuf,
    name: String,
    version: String,
}

/// The programs of a build, or where the compiler refused the text.
type Programs = Result<Vec<Program>, Vec<(PathBuf, usize)>>;

/// Takes the output of a program with the positions of its tests, and says whether to go on.
type Take<'a> = &'a mut dyn FnMut(&[usize], &str, Result<i32, Reason>) -> bool;

/// The tests of the changed packages.
#[derive(Debug)]
pub(super) struct Rust<'a> {
    shop: &'a Shop<'a>,
    workspaces: Vec<Workspace>,
    /// The paths of modules that the change touches, such as `tree::store::`.
    near: Vec<String>,
    programs: Vec<Program>,
    /// Folders `target` in the copy, where tests may write.
    scratch: Vec<PathBuf>,
    /// The programs that do not list their tests.
    unloaded: Vec<String>,
}

impl<'a> Rust<'a> {
    /// The packages around the changed `files`.
    ///
    /// # Errors
    ///
    /// When Cargo does not know them.
    pub(super) fn new(shop: &'a Shop<'a>, files: &[PathBuf]) -> Result<Self, Refusal> {
        let mut own = Self {
            shop,
            workspaces: Vec::new(),
            near: Vec::new(),
            programs: Vec::new(),
            scratch: Vec::new(),
            unloaded: Vec::new(),
        };
        for file in files {
            let full = shop.checkout.join(file);
            let mut above = full.ancestors().skip(1);
            let folder = above
                .by_ref()
                .take_while(|folder| folder.starts_with(shop.checkout))
                .find(|folder| folder.join("Cargo.toml").is_file());
            let Some(folder) = folder else {
                let why = format!("no Cargo.toml above {}", file.display());
                return Err(Refusal::new(why, "add the file to a package"));
            };
            own.add(folder, &full)?;
        }
        Ok(own)
    }

    fn add(&mut self, folder: &Path, file: &Path) -> Result<(), Refusal> {
        let root = self.shop.checkout;
        let relative = |path: &Path| path.strip_prefix(root).map(Path::to_path_buf).ok();
        let is_known = |own: &Workspace| {
            let mut crates = own.crates.iter();
            crates.any(|package| root.join(&package.folder) == folder)
        };
        if !self.workspaces.iter().any(is_known) {
            let found = MetadataCommand::new()
                .manifest_path(folder.join("Cargo.toml"))
                .current_dir(folder)
                .no_deps()
                .other_options(vec!["--offline".to_owned()])
                .exec()
                .map_err(|error| cargo_failed(&error.to_string()))?;
            let place = relative(found.workspace_root.as_std_path());
            let place = place.ok_or_else(|| cargo_failed("its workspace is outside"))?;
            let is_own = |own: &&Package| {
                let manifest = own.manifest_path.as_std_path();
                manifest.parent() == Some(folder)
            };
            let package = found.packages.iter().find(is_own);
            let package = package.ok_or_else(|| cargo_failed("the package has no name"))?;
            let new = Crate {
                name: package.name.to_string(),
                version: package.version.to_string(),
                folder: relative(folder).unwrap_or_default(),
                roots: roots(package)
                    .iter()
                    .filter_map(|own| relative(own))
                    .collect(),
                has_library: package.targets.iter().any(is_library),
            };
            let folders = found.packages.iter();
            let folders = folders.filter_map(|own| relative(own.manifest_path.as_std_path()));
            for manifest in folders {
                let target = self
                    .shop
                    .room
                    .tree()
                    .join(manifest)
                    .with_file_name("target");
                if !self.scratch.contains(&target) {
                    self.scratch.push(target);
                }
            }
            if let Some(known) = self.workspaces.iter_mut().find(|own| own.folder == place) {
                known.crates.push(new);
            } else {
                let built = found.build_directory.unwrap_or(found.target_directory);
                self.workspaces.push(Workspace {
                    folder: place,
                    crates: vec![new],
                    members: found
                        .packages
                        .iter()
                        .map(|own| own.name.to_string())
                        .collect(),
                    built: built.into_std_path_buf(),
                });
            }
        }
        if let Ok(inside) = file.strip_prefix(folder.join("src")) {
            self.near.push(module_of(inside));
        }
        Ok(())
    }

    /// Builds the tests of the targets `which`, and gives their programs.
    fn programs(&self, which: &[&str], until: Instant) -> Result<Programs, Refusal> {
        let mut all = Vec::new();
        for own in &self.workspaces {
            match self.programs_of(own, which, until)? {
                Ok(found) => all.extend(found),
                Err(places) => return Ok(Err(places)),
            }
        }
        Ok(Ok(all))
    }

    fn programs_of(
        &self,
        own: &Workspace,
        which: &[&str],
        until: Instant,
    ) -> Result<Programs, Refusal> {
        let folder = self.shop.room.tree().join(&own.folder);
        let mut cargo = self.shop.tool("cargo");
        cargo
            .current_dir(&folder)
            .env(
                "RUSTC_WORKSPACE_WRAPPER",
                self.shop.room.build().join("wrap"),
            )
            .args(["test", "--no-run", "--offline", "--locked"])
            .arg("--message-format=json")
            .args(which);
        // Cargo stops when it is asked for a library and no package has one.
        if which == PRODUCT && own.crates.iter().any(|package| package.has_library) {
            cargo.arg("--lib");
        }
        for package in &own.crates {
            cargo.args(["-p", &package.spec(&self.shop.room.tree())]);
            for setting in ["opt-level=0", "debug=false"] {
                let key = format!("profile.dev.package.{}.{setting}", package.name);
                cargo.args(["--config", &key]);
            }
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
        if ended.status == 0 {
            let found = lines.programs.into_iter().filter_map(|(id, path)| {
                let package = own.crates.iter().find(|own| own.is_named(&id))?;
                Some(Program {
                    path,
                    folder: self.shop.room.tree().join(&package.folder),
                    name: package.name.clone(),
                    version: package.version.clone(),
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
        for (at, program) in self.programs.iter().enumerate().skip(first) {
            let mut command = self.command(program);
            command.args(["--list", "--format", "terse"]);
            // One with a harness of its own can fail to know the question.
            let until = until.min(Instant::now() + Duration::from_secs(10));
            let (text, status) = self.shop.test(&command, &self.scratch, until, |_| false);
            if status != Ok(0) {
                self.unloaded.push(program.file_name());
                continue;
            }
            let names = text.lines().filter_map(|line| line.strip_suffix(": test"));
            all.extend(names.map(|name| Test {
                program: at,
                name: name.to_owned(),
            }));
        }
        all
    }

    fn command(&self, program: &Program) -> Command {
        let mut command = self.shop.tool(&program.path);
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
            let own = asked
                .iter()
                .copied()
                .filter(|test| tests[*test].program == at);
            let all: Vec<usize> = own.collect();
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
    fn file_name(&self) -> String {
        let name = self.path.file_name().unwrap_or_default().to_string_lossy();
        let name = name.rsplit_once('-').map_or(&*name, |(name, _)| name);
        format!("the test program {name}")
    }
}

impl Crate {
    /// The name that only this package in the copy `tree` has. A package from outside can have the same
    /// name, also in the same version.
    fn spec(&self, tree: &Path) -> String {
        let folder: PathBuf = tree.join(&self.folder).components().collect();
        let (name, version) = (&self.name, &self.version);
        format!("path+file://{}#{name}@{version}", folder.display())
    }

    /// Whether the package ID of Cargo is about this one: `path+file:///a/b#name@1.0.0`, or
    /// `path+file:///a/name#1.0.0` when the folder has the name.
    fn is_named(&self, id: &str) -> bool {
        let Some((place, rest)) = id.rsplit_once('#') else {
            return id.starts_with(&format!("{} ", self.name));
        };
        match rest.split_once('@') {
            Some((name, _)) => name == self.name,
            None => place.rsplit('/').next() == Some(&self.name),
        }
    }
}

fn cargo_failed(why: &str) -> Refusal {
    Refusal::new(
        format!("the tests do not build: {why}"),
        "make `cargo test --no-run --offline` pass first",
    )
}

fn is_library(target: &Target) -> bool {
    target.kind.iter().any(|kind| {
        matches!(
            kind,
            TargetKind::Lib
                | TargetKind::RLib
                | TargetKind::DyLib
                | TargetKind::CDyLib
                | TargetKind::StaticLib
                | TargetKind::ProcMacro
        )
    })
}

/// The first files of the library and the programs of a package.
fn roots(package: &Package) -> Vec<PathBuf> {
    let is_product = |own: &&Target| is_library(own) || own.kind.contains(&TargetKind::Bin);
    let targets = package.targets.iter();
    let targets = targets.filter(is_product);
    targets
        .map(|own| own.src_path.as_std_path().to_path_buf())
        .collect()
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
        let crates = self.workspaces.iter().flat_map(|own| &own.crates);
        for root in crates.flat_map(|own| &own.roots) {
            let text = match files.get(root) {
                Some(text) => text.clone(),
                None => std::fs::read_to_string(self.shop.checkout.join(root))
                    .map_err(|error| cargo_failed(&error.to_string()))?,
            };
            files.insert(root.clone(), text + SWITCH);
        }
        Ok(())
    }

    fn build(&mut self, until: Instant) -> Result<Built, Refusal> {
        let failed = |error: std::io::Error| cargo_failed(&error.to_string());
        let wrapper = self.shop.room.build().join("wrap");
        if !wrapper.exists() {
            std::fs::write(&wrapper, WRAPPER).map_err(failed)?;
            let mode = std::os::unix::fs::PermissionsExt::from_mode(0o755);
            std::fs::set_permissions(&wrapper, mode).map_err(failed)?;
        }
        for folder in &self.scratch {
            std::fs::create_dir_all(folder).map_err(failed)?;
        }
        for own in &self.workspaces {
            seed::take(&own.built, &self.shop.room.build(), &own.members);
            self.lock(own, until)?;
        }
        Ok(match self.programs(PRODUCT, until)? {
            Ok(programs) => {
                self.programs = programs;
                Built::Ready
            }
            Err(places) => Built::Refused(places),
        })
    }

    fn tests(&mut self, until: Instant) -> Result<Vec<Test>, Refusal> {
        Ok(self.list(0, until))
    }

    fn more(&mut self, until: Instant) -> Option<Vec<Test>> {
        let has_any = self
            .workspaces
            .iter()
            .flat_map(|own| &own.crates)
            .any(|own| {
                let folder = self.shop.checkout.join(&own.folder).join("tests");
                folder.is_dir()
            });
        if !has_any {
            return None;
        }
        let last = self.shop.room.note(MORE).and_then(|text| text.parse().ok());
        let left = until.saturating_duration_since(Instant::now());
        if last.is_some_and(|last: u64| last > left.as_secs()) {
            return Some(Vec::new());
        }
        let begun = Instant::now();
        let built = self.programs(&["--tests"], until);
        let is_late = Instant::now() >= until;
        let seconds = begun.elapsed().as_secs() * if is_late { 4 } else { 1 };
        self.shop.room.keep_note(MORE, &seconds.to_string());
        let Ok(Ok(programs)) = built else {
            return Some(Vec::new());
        };
        let first = self.programs.len();
        let known: BTreeSet<PathBuf> = self.programs.iter().map(|own| own.path.clone()).collect();
        let new = programs
            .into_iter()
            .filter(|own| !known.contains(&own.path));
        self.programs.extend(new);
        Some(self.list(first, until))
    }

    fn code(&self, path: &Path, until: Instant) -> Option<String> {
        let spaces = self.workspaces.iter();
        let all = spaces.flat_map(|space| space.crates.iter().map(move |own| (space, own)));
        let near = all.filter(|(_, package)| path.starts_with(&package.folder));
        let (space, own) = near.max_by_key(|(_, package)| package.folder.as_os_str().len())?;
        self.lock(space, until).ok()?;
        let file = self.shop.room.build().join("code.s");
        let _old = std::fs::remove_file(&file);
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
                let notes = std::fs::read(&file).unwrap_or_default();
                let _read = std::fs::remove_file(&file);
                let notes = String::from_utf8_lossy(&notes).into_owned();
                let notes = notes.lines().filter_map(|line| line.split_once('\t'));
                for (id, name) in notes {
                    let Ok(id) = id.parse() else { continue };
                    match place.get(name) {
                        Some(test) => all.pairs.push((id, *test)),
                        // A thread of its own, or a program that a test has started.
                        None => all.outside.push((id, program)),
                    }
                }
                true
            },
        );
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
    fn a_package_is_known_by_both_forms_of_its_id() {
        let own = Crate {
            name: "app".to_owned(),
            version: "1.0.0".to_owned(),
            folder: PathBuf::new(),
            roots: Vec::new(),
            has_library: true,
        };
        assert!(own.is_named("path+file:///x/app#1.0.0"));
        assert!(own.is_named("path+file:///x/y#app@1.0.0"));
        assert!(!own.is_named("path+file:///x/app#other@1.0.0"));
        assert!(!own.is_named("path+file:///x/other#1.0.0"));
    }
}
