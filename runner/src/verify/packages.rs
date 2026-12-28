//! The package providers of `[repo] packages` (design D-5, xtask report 7b item 2).
//!
//! - `cargo`: the members of `cargo metadata`, as the first project's xtask read them. A changed
//!   `[scope] build_inputs` path outside every crate marks every crate, unless a unit owns the
//!   path, no row that owns it is a glob, and none holds a crate.
//! - `globs`: the `[[unit]]` rows of `harness/project.toml`. The default provider of
//!   `[workspace] layout = "monorepo"` with units. A unit `path` takes one of three forms:
//!   - a folder (`services/api`): one package, named after the row, that owns every file
//!     under the folder;
//!   - a file glob, any glob with `**` (`apps/web/**`, `libs/*/src/**`): one package, named
//!     after the row, that owns the files the glob matches; its folder, which `{path}`
//!     renders, is the part before the first glob character;
//!   - a folder glob, a glob with `*` or `?` but no `**` (`services/*`): one package per
//!     folder it matches on disk, named after the folder's last part, that owns every file
//!     under that folder.
//!
//!   `[` is a literal character, as in the other harness globs. Two packages with one name
//!   are a config error. A package has no library target and no dependencies. A changed file
//!   marks every package that owns it; a changed `[scope] build_inputs` path outside every
//!   package marks every package (shared build inputs), and a `harness_inputs` path marks
//!   the `harness_packages` packages (a row name there stands for every package of the row).
//! - `none`: no packages. `scope = "changed-units"` steps skip and `{packages}` renders no
//!   word.
//!
//! Only the `cargo` provider runs `cargo metadata`.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use crate::config::gates::{Action, Scope, Step};
use crate::config::project::{Packages, Project, Unit};
use crate::exit::HarnessError;
use crate::verify::crates::{self, Crate};

/// The packages of the checkout at `root`, sorted by name.
///
/// # Errors
///
/// Returns the error of `cargo metadata` for the `cargo` provider, and a config error when two
/// `globs` packages share a name.
pub fn workspace_packages(root: &Path, project: &Project) -> Result<Vec<Crate>, HarnessError> {
    match project.packages(root) {
        Packages::Cargo => crates::workspace_crates(root),
        Packages::Globs => {
            let mut found = Vec::new();
            for unit in &project.units {
                found.extend(unit_packages(root, unit)?);
            }
            found.sort_by(|left, right| left.name.cmp(&right.name));
            if let Some(pair) = found.windows(2).find(|pair| pair[0].name == pair[1].name) {
                return Err(HarnessError::Config {
                    path: PathBuf::from(crate::config::project::FILE),
                    line: None,
                    message: format!(
                        "two units name the package `{}`: `{}` and `{}`; rename a unit or a folder",
                        pair[0].name,
                        pair[0].dir.display(),
                        pair[1].dir.display()
                    ),
                });
            }
            Ok(found)
        }
        Packages::None => Ok(Vec::new()),
    }
}

/// The packages a change touches: the `globs` packages that own a changed file, else
/// [`crates::changed_crates_with`]. There, a build input in a unit marks every crate only when
/// a row that owns the path is a glob or holds a crate folder.
#[must_use]
pub fn changed_packages(
    root: &Path,
    project: &Project,
    workspace: &[Crate],
    changed: &[PathBuf],
) -> Vec<String> {
    if project.packages(root) != Packages::Globs {
        // `Packages::None` has no crates, so the answer changes nothing there.
        let unit_local = |path: &Path| {
            let owning: Vec<&Unit> = project
                .units
                .iter()
                .filter(|unit| unit.owns(path))
                .collect();
            // A glob row cannot be probed with a file name, so it counts as holding one.
            let holds_crate = |unit: &&Unit| {
                unit.is_glob()
                    || workspace
                        .iter()
                        .any(|krate| unit.owns(&krate.dir.join("_")))
            };
            !owning.is_empty() && !owning.iter().any(holds_crate)
        };
        return crates::changed_crates_with(workspace, changed, &project.scope, &unit_local);
    }
    // Sorted by name, as `touched` is, so a shared build input lists packages in one order.
    let all = || {
        let mut names: Vec<String> = workspace.iter().map(|krate| krate.name.clone()).collect();
        names.sort();
        names
    };
    let mut touched = BTreeSet::new();
    for path in changed {
        let owners = owners(project, workspace, path);
        let text = crate::walk::path_text(path);
        let matches = |globs: &[String]| {
            globs
                .iter()
                .any(|glob| crate::walk::glob_matches(glob, &text))
        };
        if !owners.is_empty() {
            touched.extend(owners);
        } else if matches(&project.scope.build_inputs) && crates::shapes_builds(path) {
            return all();
        } else if matches(&project.scope.harness_inputs) {
            touched.extend(harness_packages(project, workspace));
        }
    }
    touched.into_iter().collect()
}

/// The names of the packages in `workspace` that own the file `path`.
fn owners(project: &Project, workspace: &[Crate], path: &Path) -> Vec<String> {
    let mut names = Vec::new();
    for unit in project.units.iter().filter(|unit| unit.owns(path)) {
        match unit.folder_of(path) {
            Some(folder) => names.extend(
                workspace
                    .iter()
                    .filter(|krate| krate.dir == folder)
                    .map(|krate| krate.name.clone()),
            ),
            None => names.push(unit.name.clone()),
        }
    }
    names
}

/// The packages `[scope] harness_packages` names: by package name, or by the name of the row
/// that expanded into them.
fn harness_packages(project: &Project, workspace: &[Crate]) -> Vec<String> {
    let listed = |name: &str| {
        project
            .scope
            .harness_packages
            .iter()
            .any(|item| item == name)
    };
    let mut names: Vec<String> = workspace
        .iter()
        .filter(|krate| listed(&krate.name))
        .map(|krate| krate.name.clone())
        .collect();
    for unit in project.units.iter().filter(|unit| listed(&unit.name)) {
        if unit.is_folder_glob() {
            names.extend(
                workspace
                    .iter()
                    .filter(|krate| unit.owns(&krate.dir.join("_")))
                    .map(|krate| krate.name.clone()),
            );
        }
    }
    names
}

fn package(name: &str, dir: PathBuf) -> Crate {
    Crate {
        name: name.to_owned(),
        dir,
        deps: Vec::new(),
        has_lib: false,
    }
}

/// The packages of one unit row: the row itself, or each folder its folder glob matches.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when a folder cannot be read.
pub(crate) fn unit_packages(root: &Path, unit: &Unit) -> Result<Vec<Crate>, HarnessError> {
    if !unit.is_folder_glob() {
        return Ok(vec![package(&unit.name, unit.dir())]);
    }
    let glob = unit.path.trim_end_matches('/');
    let mut found = Vec::new();
    // Walk only below the literal folder part of the glob.
    let mut stack = vec![unit.dir()];
    while let Some(dir) = stack.pop() {
        for entry in crate::config::entries(&root.join(&dir))? {
            let file_name = entry.file_name();
            let text = file_name.to_string_lossy();
            let skip = text.starts_with('.')
                || text == "target"
                || crate::walk::SKIPPED_NAMES.contains(&text.as_ref());
            if skip || !entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                continue;
            }
            let child = dir.join(&file_name);
            let child_text = crate::walk::path_text(&child);
            if crate::walk::glob_matches(glob, &child_text) {
                found.push(package(&text, child.clone()));
            }
            if child.components().count() < glob.split('/').count() {
                stack.push(child);
            }
        }
    }
    found.sort_by(|left, right| left.dir.cmp(&right.dir));
    Ok(found)
}

/// A unit program that takes the names or paths of the selected packages.
pub(crate) fn expands_units(step: &Step) -> bool {
    step.scope == Scope::ChangedCrates
        && matches!(&step.action, Action::Program { args, .. }
            if args.iter().any(|arg| arg == "{packages}"))
}

/// A nested Cargo workspace can supply a library for a local command. Only the
/// root provider supplies package arguments. Let Cargo report unreadable manifests.
pub(crate) fn has_library(
    root: &Path,
    step: &Step,
    provider_has_lib: impl FnOnce() -> bool,
) -> bool {
    if expands_units(step) {
        return provider_has_lib();
    }
    let folder = step.dir.as_ref().map(|dir| root.join(dir));
    match folder.filter(|folder| folder.join("Cargo.toml").is_file()) {
        Some(folder) => crates::workspace_crates(&folder)
            .map_or(true, |crates| crates.iter().any(|krate| krate.has_lib)),
        None => provider_has_lib(),
    }
}

/// The step folder relative to the project. Both an omitted directory and `.` mean the root.
pub(crate) fn step_dir(step: &Step) -> Option<&Path> {
    let dir = Path::new(step.dir.as_deref()?);
    let relative = dir.strip_prefix(".").unwrap_or(dir);
    (!relative.as_os_str().is_empty()).then_some(relative)
}

/// Expand folder globs even when Cargo supplies the package names for the root.
pub(crate) fn unit_folders<'a>(
    root: &Path,
    project: &'a Project,
) -> Result<Vec<(&'a Unit, PathBuf)>, HarnessError> {
    let mut found = Vec::new();
    for unit in &project.units {
        let packages = unit_packages(root, unit)?;
        found.extend(packages.into_iter().map(|package| (unit, package.dir)));
    }
    Ok(found)
}

/// The name and folder of each package, for `{path}` in `[repo] package_arg`.
#[must_use]
pub fn package_dirs(packages: &[Crate]) -> Vec<(String, String)> {
    packages
        .iter()
        .map(|krate| {
            let dir = crate::walk::path_text(&krate.dir);
            let dir = if dir.is_empty() { ".".to_owned() } else { dir };
            (krate.name.clone(), dir)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::project::Unit;
    use crate::fixture::Fixture;

    #[test]
    fn none_provider_has_no_packages_and_runs_no_cargo() {
        let fixture = Fixture::new("packages_none");
        assert_eq!(
            workspace_packages(fixture.root(), &Project::default()).unwrap(),
            Vec::<Crate>::new()
        );
    }

    /// A folder that cannot be read is an error: its units would leave the run with no word.
    #[cfg(unix)]
    #[test]
    fn a_unit_folder_that_cannot_be_read_is_an_error() {
        let fixture = Fixture::new("packages_unreadable");
        let project = monorepo(&[("apps", "apps/*")]);
        let found = workspace_packages(fixture.root(), &project).unwrap();
        assert_eq!(found, Vec::<Crate>::new());
        std::os::unix::fs::symlink("apps", fixture.root().join("apps")).unwrap();
        let error = workspace_packages(fixture.root(), &project).unwrap_err();
        assert!(error.to_string().contains("cannot read"), "{error}");
    }

    #[test]
    fn globs_provider_reads_the_units() {
        let fixture = Fixture::new("packages_globs");
        let mut project = Project::default();
        project.repo.packages = Some(Packages::Globs);
        project.units = vec![
            Unit {
                name: "web".to_owned(),
                path: "apps/web/".to_owned(),
                packs: Vec::new(),
            },
            Unit {
                name: "api".to_owned(),
                path: "services/api".to_owned(),
                packs: Vec::new(),
            },
        ];
        let found = workspace_packages(fixture.root(), &project).unwrap();
        let names: Vec<&str> = found.iter().map(|krate| krate.name.as_str()).collect();
        assert_eq!(names, ["api", "web"]);
        assert_eq!(
            package_dirs(&found),
            [
                ("api".to_owned(), "services/api".to_owned()),
                ("web".to_owned(), "apps/web".to_owned())
            ]
        );
        let changed = [PathBuf::from("apps/web/src/main.ts")];
        assert_eq!(
            crates::changed_crates_with(&found, &changed, &project.scope, &|_| false),
            ["web"]
        );
    }

    fn monorepo(units: &[(&str, &str)]) -> Project {
        let mut project = Project::default();
        project.workspace.layout = crate::config::project::Layout::Monorepo;
        project.scope.build_inputs = vec!["package.json".to_owned(), "Cargo.lock".to_owned()];
        project.scope.harness_inputs = vec!["harness/**".to_owned()];
        project.scope.harness_packages = vec!["api".to_owned()];
        project.units = units
            .iter()
            .map(|(name, path)| Unit {
                name: (*name).to_owned(),
                path: (*path).to_owned(),
                packs: Vec::new(),
            })
            .collect();
        project
    }

    #[test]
    fn monorepo_maps_changed_files_to_glob_units() {
        let fixture = Fixture::new("packages_monorepo");
        let project = monorepo(&[
            ("api", "services/api"),
            ("web", "apps/web/**"),
            ("libs", "libs/*/src/**"),
        ]);
        assert_eq!(project.packages(fixture.root()), Packages::Globs);
        let workspace = workspace_packages(fixture.root(), &project).unwrap();
        assert_eq!(
            package_dirs(&workspace),
            [
                ("api".to_owned(), "services/api".to_owned()),
                ("libs".to_owned(), "libs".to_owned()),
                ("web".to_owned(), "apps/web".to_owned())
            ]
        );
        let changed = |paths: &[&str]| -> Vec<String> {
            let paths: Vec<PathBuf> = paths.iter().map(PathBuf::from).collect();
            changed_packages(fixture.root(), &project, &workspace, &paths)
        };
        assert_eq!(changed(&["apps/web/src/main.ts"]), ["web"]);
        assert_eq!(changed(&["libs/x/src/a.rs"]), ["libs"]);
        assert_eq!(changed(&["libs/x/README.md"]), [""; 0]);
        assert_eq!(changed(&["docs/a.md"]), [""; 0]);
        assert_eq!(changed(&["harness/gates.toml"]), ["api"]);
        assert_eq!(
            changed(&["docs/a.md", "package.json"]),
            ["api", "libs", "web"]
        );
    }

    #[test]
    fn cargo_provider_keeps_a_unit_input_inside_a_unit_without_crates() {
        let fixture = Fixture::new("packages_cargo_unit_input");
        let workspace = [package("api", PathBuf::from("services/api"))];
        let changed = |units: &[(&str, &str)], path: &str| -> Vec<String> {
            let mut project = monorepo(units);
            project.repo.packages = Some(Packages::Cargo);
            project.scope.build_inputs = vec![
                "Cargo.lock".to_owned(),
                "apps/web/pnpm-lock.yaml".to_owned(),
                "services/.cargo/**".to_owned(),
                "clippy.toml".to_owned(),
            ];
            changed_packages(fixture.root(), &project, &workspace, &[PathBuf::from(path)])
        };
        let web = [("web", "apps/web")];
        assert_eq!(changed(&web, "apps/web/pnpm-lock.yaml"), [""; 0]);
        assert_eq!(changed(&[], "apps/web/pnpm-lock.yaml"), ["api"]);
        assert_eq!(changed(&web, "Cargo.lock"), ["api"]);
        // A plain unit that holds a crate keeps the trigger, and so does a glob row.
        let plain = [("services", "services")];
        assert_eq!(changed(&plain, "services/.cargo/config.toml"), ["api"]);
        let services = [("services", "services/*")];
        assert_eq!(changed(&services, "services/.cargo/config.toml"), ["api"]);
        let nested = [package("api", PathBuf::from("apps/api"))];
        let mut project = monorepo(&[("apps", "apps/*")]);
        project.repo.packages = Some(Packages::Cargo);
        project.scope.build_inputs = vec!["apps/web/pnpm-lock.yaml".to_owned()];
        let lockfile = [PathBuf::from("apps/web/pnpm-lock.yaml")];
        assert_eq!(
            changed_packages(fixture.root(), &project, &nested, &lockfile),
            ["api"]
        );
        // A skipped build input that is also a harness input still marks the harness packages.
        project.units = monorepo(&web).units;
        project.scope.harness_inputs = vec!["apps/web/**".to_owned()];
        assert_eq!(
            changed_packages(fixture.root(), &project, &workspace, &lockfile),
            ["api"]
        );
        assert_eq!(changed(&[("all", "**")], "Cargo.lock"), ["api"]);
        // A glob row always keeps the trigger: a probe file cannot prove that it holds no crate.
        assert_eq!(
            changed(&[("apps", "apps/*")], "apps/web/pnpm-lock.yaml"),
            ["api"]
        );
        // A `**` file glob can own a root input and yet not match a probe file in a crate.
        assert_eq!(changed(&[("config", "**/*.toml")], "clippy.toml"), ["api"]);
        assert_eq!(
            changed(
                &[("all", "**"), ("web", "apps/web")],
                "apps/web/pnpm-lock.yaml"
            ),
            ["api"]
        );
    }

    #[test]
    fn a_repo_layout_keeps_its_old_provider() {
        let fixture = Fixture::new("packages_repo_layout");
        let mut project = monorepo(&[("api", "services/api")]);
        project.workspace.layout = crate::config::project::Layout::Repo;
        assert_eq!(project.packages(fixture.root()), Packages::None);
    }

    #[test]
    fn globs_provider_expands_a_glob_path() {
        let fixture = Fixture::new("packages_globs_expand");
        fixture.write("services/api/main.go", "package main\n");
        fixture.write("services/worker/main.go", "package main\n");
        fixture.write("services/readme.md", "x\n");
        fixture.write("services/node_modules/x/a.js", "x\n");
        let mut project = Project::default();
        project.repo.packages = Some(Packages::Globs);
        project.units = vec![Unit {
            name: "services".to_owned(),
            path: "services/*".to_owned(),
            packs: Vec::new(),
        }];
        let found = workspace_packages(fixture.root(), &project).unwrap();
        assert_eq!(
            package_dirs(&found),
            [
                ("api".to_owned(), "services/api".to_owned()),
                ("worker".to_owned(), "services/worker".to_owned())
            ]
        );
    }

    #[test]
    fn a_folder_glob_maps_changed_files_to_each_folder() {
        let fixture = Fixture::new("packages_folder_glob_changed");
        fixture.write("services/api/main.go", "package main\n");
        fixture.write("services/worker/main.go", "package main\n");
        let mut project = monorepo(&[("services", "services/*"), ("web", "apps/web/**")]);
        project.scope.harness_packages = vec!["services".to_owned()];
        let workspace = workspace_packages(fixture.root(), &project).unwrap();
        assert_eq!(
            package_dirs(&workspace),
            [
                ("api".to_owned(), "services/api".to_owned()),
                ("web".to_owned(), "apps/web".to_owned()),
                ("worker".to_owned(), "services/worker".to_owned())
            ]
        );
        let changed = |paths: &[&str]| -> Vec<String> {
            let paths: Vec<PathBuf> = paths.iter().map(PathBuf::from).collect();
            changed_packages(fixture.root(), &project, &workspace, &paths)
        };
        assert_eq!(changed(&["services/api/main.go"]), ["api"]);
        assert_eq!(changed(&["services/readme.md"]), [""; 0]);
        assert_eq!(changed(&["package.json"]), ["api", "web", "worker"]);
        assert_eq!(changed(&["harness/gates.toml"]), ["api", "worker"]);
    }

    #[test]
    fn two_packages_with_one_name_are_a_config_error() {
        let fixture = Fixture::new("packages_duplicate_name");
        fixture.write("services/api/main.go", "package main\n");
        let project = monorepo(&[("services", "services/*"), ("api", "apps/api")]);
        let error = workspace_packages(fixture.root(), &project).unwrap_err();
        assert!(error.to_string().contains("`api`"), "{error}");
    }
}
