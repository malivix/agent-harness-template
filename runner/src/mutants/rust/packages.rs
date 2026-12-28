//! The packages of the project: which changed, and which have tests that run the changed ones.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use cargo_metadata::{DependencyKind, MetadataCommand, Package, Target, TargetKind};

use super::cargo_failed;
use super::seen::{self, Seen, tidy};
use crate::mutants::Refusal;

/// A file that `cargo test` makes a test program from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Goal {
    /// Its first file, relative to the checkout.
    pub(super) root: PathBuf,
    pub(super) name: String,
    /// It runs its tests by itself, and can have some that no list shows.
    pub(super) is_custom: bool,
    /// What its text has.
    pub(super) seen: Seen,
}

/// A package whose tests are asked.
#[expect(
    clippy::struct_excessive_bools,
    reason = "each one is a fact of the manifest, and none follows from another"
)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Crate {
    pub(super) name: String,
    pub(super) version: String,
    /// The folder of its manifest, relative to the checkout.
    pub(super) folder: PathBuf,
    /// The first file of its library and of each program, relative to the checkout.
    pub(super) roots: Vec<PathBuf>,
    /// Some packages hold only programs.
    pub(super) has_library: bool,
    pub(super) goals: Vec<Goal>,
    /// Its documentation can have examples, which `cargo test` runs.
    pub(super) has_examples: bool,
    /// It has features that a plain build leaves out.
    pub(super) has_features: bool,
    /// The names by which a script or another language starts or loads it.
    pub(super) names: BTreeSet<String>,
}

/// Packages with one `Cargo.lock`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Workspace {
    /// Its folder, relative to the checkout.
    pub(super) folder: PathBuf,
    /// The changed packages.
    pub(super) crates: Vec<Crate>,
    /// Packages that are the same and use a changed one.
    pub(super) users: Vec<Crate>,
    /// The names of all packages in it.
    pub(super) members: BTreeSet<String>,
    /// Where the project itself builds.
    pub(super) built: PathBuf,
    packages: Vec<Package>,
}

/// The packages around a change.
#[derive(Debug, Default)]
pub(super) struct Packages {
    pub(super) workspaces: Vec<Workspace>,
    /// The folders of the changed packages that also run while other code is built.
    pub(super) at_build: BTreeSet<PathBuf>,
    /// Tests that nobody can ask, each with the reason.
    pub(super) unasked: Vec<String>,
}

impl Workspace {
    fn load(root: &Path, folder: &Path) -> Result<Self, Refusal> {
        let found = MetadataCommand::new()
            .manifest_path(folder.join("Cargo.toml"))
            .current_dir(folder)
            .no_deps()
            .other_options(vec!["--offline".to_owned()])
            .exec()
            .map_err(|error| cargo_failed(&error.to_string()))?;
        let place = found.workspace_root.as_std_path().strip_prefix(root);
        let place = place.map_err(|_error| cargo_failed("its workspace is outside"))?;
        let built = found.build_directory.unwrap_or(found.target_directory);
        let names = found.packages.iter().map(|own| own.name.to_string());
        Ok(Self {
            folder: place.to_path_buf(),
            members: names.collect(),
            built: built.into_std_path_buf(),
            packages: found.packages,
            ..Self::default()
        })
    }

    fn package(&self, folder: &Path) -> Option<&Package> {
        self.packages.iter().find(|own| folder_of(own) == folder)
    }

    /// The folders `target` beside its manifests, relative to the checkout.
    pub(super) fn targets(&self, root: &Path) -> Vec<PathBuf> {
        let folders = self
            .packages
            .iter()
            .map(|own| folder_of(own).join("target"));
        let own = folders.filter_map(|own| Some(own.strip_prefix(root).ok()?.to_path_buf()));
        own.collect()
    }
}

fn folder_of(package: &Package) -> &Path {
    let manifest = package.manifest_path.as_std_path();
    manifest.parent().unwrap_or(manifest)
}

impl Packages {
    /// The packages around the changed `changed` files among the `files` of the checkout `root`.
    ///
    /// # Errors
    ///
    /// When Cargo does not know the changed ones.
    pub(super) fn new(
        root: &Path,
        changed: &[PathBuf],
        files: &BTreeSet<PathBuf>,
    ) -> Result<Self, Refusal> {
        let mut own = Self::default();
        let mut folders = BTreeSet::new();
        for file in changed {
            let full = root.join(file);
            let mut above = full.ancestors().skip(1);
            let folder = above
                .by_ref()
                .take_while(|folder| folder.starts_with(root))
                .find(|folder| folder.join("Cargo.toml").is_file());
            let Some(folder) = folder else {
                let why = format!("no Cargo.toml above {}", file.display());
                return Err(Refusal::new(why, "add the file to a package"));
            };
            if folders.insert(folder.to_path_buf()) {
                own.add_changed(root, folder)?;
            }
        }
        own.add_users(root, &folders, files);
        own.find_at_build(root, &folders);
        Ok(own)
    }

    fn add_changed(&mut self, root: &Path, folder: &Path) -> Result<(), Refusal> {
        let is_there = |own: &Workspace| own.package(folder).is_some();
        let at = if let Some(at) = self.workspaces.iter().position(is_there) {
            at
        } else {
            self.workspaces.push(Workspace::load(root, folder)?);
            self.workspaces.len() - 1
        };
        let own = &mut self.workspaces[at];
        let package = own.package(folder);
        let package = package.ok_or_else(|| cargo_failed("the package has no name"))?;
        let new = Crate::new(root, package);
        own.crates.push(new);
        Ok(())
    }

    /// Adds each package that uses a `changed` one or another user, also in a workspace of its own.
    fn add_users(&mut self, root: &Path, changed: &BTreeSet<PathBuf>, files: &BTreeSet<PathBuf>) {
        let mut reached = changed.clone();
        let mut others: BTreeMap<PathBuf, BTreeSet<PathBuf>> = BTreeMap::new();
        for file in files.iter().filter(|own| own.ends_with("Cargo.toml")) {
            let folder = root.join(file.parent().unwrap_or(Path::new("")));
            others.insert(folder.clone(), used_by(&folder));
        }
        loop {
            let before = reached.len();
            for space in &mut self.workspaces {
                let uses = |own: &&Package| {
                    let mut used = own.dependencies.iter().filter_map(|own| own.path.as_ref());
                    used.any(|path| reached.contains(path.as_std_path()))
                };
                let new = space.packages.iter().filter(uses);
                let new: Vec<Package> = new
                    .filter(|own| !reached.contains(folder_of(own)))
                    .cloned()
                    .collect();
                for package in new {
                    reached.insert(folder_of(&package).to_path_buf());
                    space.users.push(Crate::new(root, &package));
                }
            }
            others.retain(|folder, _| {
                let is_root = |own: &Workspace| root.join(&own.folder) == *folder;
                let mut spaces = self.workspaces.iter();
                !spaces.any(|own| is_root(own) || own.package(folder).is_some())
            });
            let next = others.iter().find(|(_, used)| !used.is_disjoint(&reached));
            let next = next.map(|(folder, _)| folder.clone());
            if let Some(folder) = next {
                others.remove(&folder);
                match Workspace::load(root, &folder) {
                    Ok(space) => self.workspaces.push(space),
                    Err(_) => self.unasked.push(format!(
                        "the tests in {} (Cargo does not read it)",
                        folder.strip_prefix(root).unwrap_or(&folder).display()
                    )),
                }
            } else if reached.len() == before {
                return;
            }
        }
    }

    /// Finds the `changed` packages that a build script or a macro uses.
    fn find_at_build(&mut self, root: &Path, changed: &BTreeSet<PathBuf>) {
        let all = || self.workspaces.iter().flat_map(|own| &own.packages);
        let mut runs: BTreeSet<PathBuf> = BTreeSet::new();
        for package in all() {
            let is_macro = |own: &Target| own.kind.contains(&TargetKind::ProcMacro);
            if package.targets.iter().any(is_macro) {
                runs.insert(folder_of(package).to_path_buf());
            }
            let used = package.dependencies.iter();
            let used = used.filter(|own| own.kind == DependencyKind::Build);
            runs.extend(
                used.filter_map(|own| Some(own.path.as_ref()?.as_std_path().to_path_buf())),
            );
        }
        loop {
            let of = all().filter(|own| runs.contains(folder_of(own)));
            let used = of.flat_map(|own| &own.dependencies);
            let used = used.filter(|own| own.kind == DependencyKind::Normal);
            let used = used.filter_map(|own| Some(own.path.as_ref()?.as_std_path().to_path_buf()));
            let new: Vec<PathBuf> = used.filter(|own| !runs.contains(own)).collect();
            if new.is_empty() {
                break;
            }
            runs.extend(new);
        }
        let own = changed.intersection(&runs);
        let own = own.filter_map(|own| Some(own.strip_prefix(root).ok()?.to_path_buf()));
        self.at_build = own.collect();
    }
}

/// The folders that the manifest in `folder` names as packages that it uses.
fn used_by(folder: &Path) -> BTreeSet<PathBuf> {
    let text = std::fs::read_to_string(folder.join("Cargo.toml")).unwrap_or_default();
    let Ok(manifest) = text.parse::<toml::Table>() else {
        return BTreeSet::new();
    };
    let mut paths = BTreeSet::new();
    let mut open: Vec<&toml::Value> = manifest.values().collect();
    while let Some(value) = open.pop() {
        if let Some(table) = value.as_table() {
            if let Some(path) = table.get("path").and_then(toml::Value::as_str) {
                paths.insert(tidy(&folder.join(path)));
            }
            open.extend(table.values());
        }
    }
    paths
}

impl Crate {
    fn new(root: &Path, package: &Package) -> Self {
        let relative = |path: &Path| path.strip_prefix(root).map(Path::to_path_buf).ok();
        let folder = folder_of(package);
        let custom = custom_of(folder, &package.name);
        let read = |path: &Path| std::fs::read_to_string(root.join(path)).ok();
        let goals = package.targets.iter().filter(|own| own.test);
        let goals: Vec<Goal> = goals
            .filter_map(|own| {
                let place = relative(own.src_path.as_std_path())?;
                Some(Goal {
                    seen: seen::seen(&place, &read),
                    is_custom: custom.contains(&own.name),
                    name: own.name.clone(),
                    root: place,
                })
            })
            .collect();
        // An example stands between two of these, also in a file that the documentation includes.
        let may_have = |path: &PathBuf| {
            read(path).is_some_and(|text| text.contains("```") || text.contains("include_str!"))
        };
        let roots = roots(package);
        let roots: Vec<PathBuf> = roots.iter().filter_map(|own| relative(own)).collect();
        let code = |first: &PathBuf| {
            let known = goals.iter().find(|own| own.root == *first);
            known.map_or_else(|| seen::seen(first, &read), |own| own.seen.clone())
        };
        let has_fence = roots
            .iter()
            .any(|first| code(first).files.keys().any(may_have));
        let targets = package.targets.iter();
        let mut libraries = targets.clone().filter(|own| is_library(own));
        let is_program = |own: &&Target| own.kind.contains(&TargetKind::Bin);
        let is_loaded = |own: &&Target| {
            let kinds = [TargetKind::CDyLib, TargetKind::StaticLib, TargetKind::DyLib];
            kinds.iter().any(|kind| own.kind.contains(kind))
        };
        let named = targets.clone();
        let named = named.filter(|own| is_program(own) || is_loaded(own));
        let mut names: BTreeSet<String> = named.map(|own| own.name.clone()).collect();
        if !names.is_empty() {
            names.insert(package.name.to_string());
        }
        let plain = |own: &&String| *own != "default";
        let default = package.features.get("default");
        let is_default = |own: &&String| default.is_some_and(|all| all.contains(own));
        Self {
            name: package.name.to_string(),
            version: package.version.to_string(),
            folder: relative(folder).unwrap_or_default(),
            roots,
            has_library: targets.clone().any(is_library),
            has_examples: libraries.any(|own| own.doctest) && has_fence,
            has_features: package
                .features
                .keys()
                .filter(plain)
                .any(|own| !is_default(&own)),
            goals,
            names,
        }
    }

    /// The name that only this package in the copy `tree` has. A package from outside can have the same
    /// name, also in the same version.
    pub(super) fn spec(&self, tree: &Path) -> String {
        let folder: PathBuf = tree.join(&self.folder).components().collect();
        let (name, version) = (&self.name, &self.version);
        format!("path+file://{}#{name}@{version}", folder.display())
    }

    /// Whether the package ID of Cargo is about this one: `path+file:///a/b#name@1.0.0`, or
    /// `path+file:///a/name#1.0.0` when the folder has the name.
    pub(super) fn is_named(&self, id: &str) -> bool {
        let Some((place, rest)) = id.rsplit_once('#') else {
            return id.starts_with(&format!("{} ", self.name));
        };
        match rest.split_once('@') {
            Some((name, _)) => name == self.name,
            None => place.rsplit('/').next() == Some(&self.name),
        }
    }

    /// True for a line of `path` that a build can leave out in all its programs.
    pub(super) fn is_conditional(&self, path: &Path, line: u32) -> bool {
        let mut all = self
            .goals
            .iter()
            .filter(|own| self.roots.contains(&own.root));
        all.all(|own| own.seen.is_conditional(path, line))
    }
}

/// The names of the targets with `harness = false`. Cargo does not tell them.
fn custom_of(folder: &Path, package: &str) -> BTreeSet<String> {
    let text = std::fs::read_to_string(folder.join("Cargo.toml")).unwrap_or_default();
    let manifest = text.parse::<toml::Table>().unwrap_or_default();
    let of = |key: &str| {
        let own = manifest.get(key);
        let all = own.and_then(toml::Value::as_array).cloned();
        all.or_else(|| Some(vec![own?.clone()])).unwrap_or_default()
    };
    let all = ["lib", "bin", "test", "example"].map(of).concat();
    let is_custom = |own: &&toml::Value| {
        let harness = own.get("harness").and_then(toml::Value::as_bool);
        harness == Some(false)
    };
    let custom = all.iter().filter(is_custom);
    let name = |own: &toml::Value| {
        let name = own.get("name").and_then(toml::Value::as_str);
        name.map_or_else(|| package.replace('-', "_"), str::to_owned)
    };
    custom.map(name).collect()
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::Fixture;

    fn manifest(name: &str, more: &str) -> String {
        format!("[package]\nname = \"{name}\"\nversion = \"1.0.0\"\nedition = \"2024\"\n{more}")
    }

    #[test]
    fn each_package_that_uses_a_changed_one_is_known() {
        let fixture = Fixture::outside_home("mutants_rust_packages");
        let mut files = BTreeSet::new();
        let mut write = |folder: &str, name: &str, more: &str| {
            let (manifest_at, code) =
                (format!("{folder}Cargo.toml"), format!("{folder}src/lib.rs"));
            fixture.write(&manifest_at, &manifest(name, more));
            fixture.write(&code, "");
            files.extend([PathBuf::from(manifest_at), PathBuf::from(code)]);
        };
        let uses =
            |kind: &str, name: &str| format!("[{kind}]\n{name} = {{ path = \"../{name}\" }}\n");
        write(
            "",
            "top",
            "[workspace]\nmembers = [\"core\", \"mid\", \"far\", \"alone\", \"gen\"]\n",
        );
        write("core/", "core", "");
        write("mid/", "mid", &uses("dependencies", "core"));
        write("far/", "far", &uses("dev-dependencies", "mid"));
        write("alone/", "alone", &uses("build-dependencies", "gen"));
        write("gen/", "gen", "");
        write(
            "fuzz/",
            "fuzz",
            &format!("{}[workspace]\n", uses("dependencies", "far")),
        );
        write("broken/", "", &uses("dependencies", "core"));
        write("other/", "other", "[workspace]\n");
        let root = fixture.root().canonicalize().unwrap();
        let of = |file: &str| Packages::new(&root, &[PathBuf::from(file)], &files).unwrap();
        let names = |own: &Packages| {
            let users = own.workspaces.iter().flat_map(|own| &own.users);
            users.map(|user| user.name.clone()).collect::<Vec<_>>()
        };
        let core = of("core/src/lib.rs");
        assert_eq!(names(&core), ["mid", "far", "fuzz"]);
        assert_eq!(
            core.unasked,
            ["the tests in broken (Cargo does not read it)"]
        );
        assert!(core.at_build.is_empty());
        let made = of("gen/src/lib.rs");
        assert_eq!(names(&made), ["alone"]);
        assert_eq!(made.at_build, BTreeSet::from([PathBuf::from("gen")]));
    }

    #[test]
    fn a_target_that_runs_its_tests_by_itself_is_known() {
        let fixture = Fixture::new("mutants_rust_custom");
        let more = "[lib]\nharness = false\n[[test]]\nname = \"own\"\nharness = false\n\
                    [[test]]\nname = \"plain\"\n";
        fixture.write("Cargo.toml", &manifest("a-b", more));
        let own = custom_of(fixture.root(), "a-b");
        assert_eq!(own, BTreeSet::from(["a_b".to_owned(), "own".to_owned()]));
    }

    #[test]
    fn a_package_is_known_by_both_forms_of_its_id() {
        let fixture = Fixture::outside_home("mutants_rust_id");
        fixture.write("Cargo.toml", &manifest("app", "[workspace]\n"));
        fixture.write("src/lib.rs", "");
        let root = fixture.root().canonicalize().unwrap();
        let file = PathBuf::from("src/lib.rs");
        let all = Packages::new(&root, &[file], &BTreeSet::new()).unwrap();
        let own = &all.workspaces[0].crates[0];
        assert!(own.is_named("path+file:///x/app#1.0.0"));
        assert!(own.is_named("path+file:///x/y#app@1.0.0"));
        assert!(!own.is_named("path+file:///x/app#other@1.0.0"));
        assert!(!own.is_named("path+file:///x/other#1.0.0"));
    }
}
