//! Finds the workspace crates and the crates a change touches, for
//! `scope = "changed-crates"` and `{packages}`.
//!
//! The members and their path dependencies come from `cargo metadata --no-deps --locked`. A
//! changed crate brings in every crate that depends on it. A changed build input outside every
//! crate folder, such as `Cargo.lock` or `clippy.toml`, marks every crate, unless the caller
//! reports it as local to a unit that holds no crate. Any other path outside the crates, such
//! as `docs/**`, marks none; `when_changed` steps cover those.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use cargo_metadata::MetadataCommand;

use crate::config::project::ScopeInputs;
use crate::exit::HarnessError;
use crate::walk;

/// The paths outside the crate folders that change how every crate builds or is checked.
pub const BUILD_INPUTS: &[&str] = &[
    "Cargo.lock",
    "Cargo.toml",
    "rust-toolchain.toml",
    ".cargo/**",
    "clippy.toml",
    ".clippy.toml",
];

/// The settings of the test runner. A change to them selects one crate, so that a file that does
/// not load is still found, and not each crate.
const TEST_SETTINGS: &str = "nextest.toml";

/// True for a file that changes how code builds. The settings of a formatter, a licence check or
/// a test runner build nothing, also where the `build_inputs` of an older project name them.
pub(crate) fn shapes_builds(path: &Path) -> bool {
    let name = path.file_name().unwrap_or_default();
    ["rustfmt.toml", ".rustfmt.toml", "deny.toml", TEST_SETTINGS]
        .iter()
        .all(|other| name != *other)
}

/// The paths outside the crate folders that the tests of the harness crates read from the real
/// root: the harness data, the agent and CI config, and the hook form in `harness.md`. A change
/// to one marks only [`HARNESS_CRATES`]; any other doc edit runs no test. A crate's own
/// `clippy.toml`, which `clippy_configs` also reads, marks only that crate; CI's `test-all` covers it.
pub const HARNESS_TEST_INPUTS: &[&str] = &[
    "harness/**",
    "docs/standards/harness.md",
    ".claude/settings.json",
    ".claude/skills",
    ".claude/agents",
    ".codex/**",
    ".github/**",
    ".githooks/**",
];

/// The crates whose tests read [`HARNESS_TEST_INPUTS`].
pub const HARNESS_CRATES: &[&str] = &["xtask"];

/// One workspace member.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Crate {
    /// The package name.
    pub name: String,
    /// The crate folder, relative to the root. Empty for a package at the root.
    pub dir: PathBuf,
    /// The workspace members it depends on, in any dependency kind.
    pub deps: Vec<String>,
    /// True when the crate has a library target: `lib`, `rlib`, `dylib` or `proc-macro`. A
    /// library with `doctest = false` counts, so the doctest step reports it as `UNKNOWN`.
    pub has_lib: bool,
}

/// The start of a failure of cargo. The rest quotes the manifest, which can lie outside the
/// project, so the ledger keeps this part only.
pub(crate) const CARGO_FAILED: &str = "cargo metadata failed";

fn metadata_error(what: String) -> HarnessError {
    HarnessError::Environment {
        what,
        install: "run cargo metadata --no-deps --locked in the checkout to see the fault"
            .to_owned(),
    }
}

/// The workspace members under `root`, sorted by name.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when `cargo metadata` fails or a member sits outside
/// the root.
pub fn workspace_crates(root: &Path) -> Result<Vec<Crate>, HarnessError> {
    let metadata = MetadataCommand::new()
        .manifest_path(root.join("Cargo.toml"))
        .current_dir(root)
        .no_deps()
        .other_options(vec!["--locked".to_owned()])
        .exec()
        .map_err(|error| metadata_error(format!("{CARGO_FAILED}: {error}")))?;
    let canonical = crate::real_path::canonical(root);
    let members = metadata.workspace_packages();
    let names: BTreeSet<String> = members
        .iter()
        .map(|package| package.name.to_string())
        .collect();
    let mut found = Vec::new();
    for package in members {
        let manifest = package.manifest_path.as_std_path();
        let folder = manifest.parent().unwrap_or(manifest);
        let dir = folder
            .strip_prefix(&canonical)
            .or_else(|_| folder.strip_prefix(root))
            .map_err(|error| {
                metadata_error(format!(
                    "member {} sits outside {}: {error}",
                    package.name,
                    root.display()
                ))
            })?;
        let mut deps: Vec<String> = package
            .dependencies
            .iter()
            .filter(|dep| dep.path.is_some() && names.contains(&dep.name))
            .map(|dep| dep.name.clone())
            .collect();
        deps.sort();
        deps.dedup();
        let has_lib = package.targets.iter().any(|target| {
            target.is_lib() || target.is_rlib() || target.is_dylib() || target.is_proc_macro()
        });
        found.push(Crate {
            name: package.name.to_string(),
            dir: dir.to_path_buf(),
            deps,
            has_lib,
        });
    }
    found.sort_by(|left, right| left.name.cmp(&right.name));
    Ok(found)
}

/// The names of the crates a change touches, sorted and without repeats.
///
/// A path belongs to the crate with the deepest folder that holds it. A path outside every
/// crate folder marks every crate when it is a [`BUILD_INPUTS`] path, the harness crates when
/// it is a [`HARNESS_TEST_INPUTS`] path, and no crate otherwise.
/// Each crate that depends on a touched crate, directly or
/// not, is touched too.
#[must_use]
pub fn changed_crates(crates: &[Crate], changed: &[PathBuf]) -> Vec<String> {
    changed_crates_with(crates, changed, &ScopeInputs::default(), &|_| false)
}

/// [`changed_crates`] with the build inputs, harness inputs and harness packages of `scope`
/// (`[scope]` of `harness/project.toml`). A build input that `unit_local` accepts does not
/// mark every crate; the caller decides. It can still be a harness input.
#[must_use]
pub fn changed_crates_with(
    crates: &[Crate],
    changed: &[PathBuf],
    scope: &ScopeInputs,
    unit_local: &dyn Fn(&Path) -> bool,
) -> Vec<String> {
    let mut touched = BTreeSet::new();
    for path in changed {
        let owner = crates
            .iter()
            .filter(|krate| path.starts_with(&krate.dir))
            .max_by_key(|krate| krate.dir.components().count());
        match owner {
            Some(krate) => {
                touched.insert(krate.name.clone());
            }
            None if matches_any(&scope.build_inputs, path)
                && shapes_builds(path)
                && !unit_local(path) =>
            {
                return crates.iter().map(|krate| krate.name.clone()).collect();
            }
            None if matches_any(&scope.harness_inputs, path) => {
                touched.extend(
                    crates
                        .iter()
                        .filter(|krate| scope.harness_packages.contains(&krate.name))
                        .map(|krate| krate.name.clone()),
                );
            }
            None => {}
        }
    }
    let is_settings = |path: &PathBuf| path.file_name().is_some_and(|name| name == TEST_SETTINGS);
    if touched.is_empty() && changed.iter().any(is_settings) {
        let first = crates.iter().map(|krate| &krate.name).min();
        return first.into_iter().cloned().collect();
    }
    loop {
        let before = touched.len();
        for krate in crates {
            if krate.deps.iter().any(|dep| touched.contains(dep)) {
                touched.insert(krate.name.clone());
            }
        }
        if touched.len() == before {
            break;
        }
    }
    touched.into_iter().collect()
}

/// True when `path`, relative to the root, matches one of `globs`.
fn matches_any<S: AsRef<str>>(globs: &[S], path: &Path) -> bool {
    let text = crate::walk::path_text(path);
    globs
        .iter()
        .any(|glob| walk::glob_matches(glob.as_ref(), &text))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::Fixture;

    fn krate(name: &str, dir: &str, deps: &[&str]) -> Crate {
        Crate {
            name: name.to_owned(),
            dir: PathBuf::from(dir),
            deps: deps.iter().map(|dep| (*dep).to_owned()).collect(),
            has_lib: true,
        }
    }

    fn workspace() -> Vec<Crate> {
        vec![
            krate("api", "crates/api", &["model"]),
            krate("cli", "crates/cli", &["api"]),
            krate("model", "crates/model", &[]),
            krate("xtask", "xtask", &[]),
        ]
    }

    fn paths(list: &[&str]) -> Vec<PathBuf> {
        list.iter().map(PathBuf::from).collect()
    }

    #[test]
    fn change_inside_a_crate_marks_it() {
        let changed = paths(&["xtask/src/lib.rs"]);
        assert_eq!(changed_crates(&workspace(), &changed), ["xtask"]);
        assert_eq!(changed_crates(&workspace(), &[]), Vec::<String>::new());
    }

    #[test]
    fn harness_files_mark_the_harness_crates() {
        let crates = vec![
            krate("acme", "crates/acme", &[]),
            krate("xtask", "xtask", &[]),
        ];
        for path in [
            "harness/quality.toml",
            "harness/protected.toml",
            "harness/gates.toml",
            "docs/standards/harness.md",
            ".github/workflows/ci.yml",
            ".claude/settings.json",
            ".claude/skills",
            ".claude/agents",
        ] {
            assert_eq!(
                changed_crates(&crates, &paths(&[path])),
                ["xtask"],
                "{path}"
            );
        }
    }

    #[test]
    fn paths_that_are_not_build_inputs_mark_no_crate() {
        for path in [
            "docs/x.md",
            "docs/standards/code.md",
            "README.md",
            "config/Cargo.lock",
        ] {
            let changed = paths(&[path]);
            assert_eq!(
                changed_crates(&workspace(), &changed),
                Vec::<String>::new(),
                "{path}"
            );
        }
        let changed = paths(&["docs/x.md", "xtask/src/lib.rs"]);
        assert_eq!(changed_crates(&workspace(), &changed), ["xtask"]);
    }

    #[test]
    fn reverse_dependents_are_added() {
        let changed = paths(&["crates/model/src/lib.rs"]);
        assert_eq!(
            changed_crates(&workspace(), &changed),
            ["api", "cli", "model"]
        );
    }

    #[test]
    fn settings_that_build_nothing_mark_no_crate_or_one() {
        let mut scope = ScopeInputs::default();
        // As an older project lists them.
        let old = ["rustfmt.toml", "deny.toml", ".config/nextest.toml"];
        scope.build_inputs.extend(old.map(str::to_owned));
        let marked = |names: &[&str]| {
            changed_crates_with(&workspace(), &paths(names), &scope, &|_| false).len()
        };
        assert_eq!(marked(&["rustfmt.toml", "deny.toml"]), 0);
        assert_eq!(marked(&[".config/nextest.toml"]), 1);
        assert_eq!(
            marked(&[".config/nextest.toml", "Cargo.lock"]),
            workspace().len()
        );
    }

    #[test]
    fn build_input_outside_every_crate_marks_all() {
        for path in [
            "Cargo.lock",
            "Cargo.toml",
            "rust-toolchain.toml",
            ".cargo/config.toml",
            "clippy.toml",
            ".clippy.toml",
        ] {
            let changed = paths(&["xtask/src/lib.rs", path]);
            assert_eq!(
                changed_crates(&workspace(), &changed),
                ["api", "cli", "model", "xtask"],
                "{path}"
            );
        }
    }

    #[test]
    fn marks_crates_with_a_library_target() {
        let fixture = Fixture::new("marks_crates_with_a_library_target");
        fixture.write(
            "Cargo.toml",
            "[workspace]\nmembers = [\"lib\", \"bin\", \"off\"]\nresolver = \"3\"\n",
        );
        let package = |name: &str| format!("[package]\nname = \"{name}\"\nedition = \"2024\"\n");
        fixture.write("lib/Cargo.toml", &package("lib"));
        fixture.write("lib/src/lib.rs", "");
        fixture.write("bin/Cargo.toml", &package("bin"));
        fixture.write("bin/src/main.rs", "fn main() {}\n");
        fixture.write(
            "off/Cargo.toml",
            &format!("{}[lib]\ndoctest = false\n", package("off")),
        );
        fixture.write("off/src/lib.rs", "");
        let crates = workspace_crates(fixture.root()).unwrap();
        let marked: Vec<(&str, bool)> = crates
            .iter()
            .map(|krate| (krate.name.as_str(), krate.has_lib))
            .collect();
        // A library with `doctest = false` stays in, so its empty doc-test run is UNKNOWN.
        assert_eq!(marked, [("bin", false), ("lib", true), ("off", true)]);
    }

    #[test]
    fn reads_workspace_crates_from_cargo_metadata() {
        let fixture = Fixture::new("reads_members_and_path_dependencies_from_cargo_metadata");
        fixture.write(
            "Cargo.toml",
            "[workspace]\nmembers = [\"a\", \"crates/b\"]\nresolver = \"3\"\n",
        );
        fixture.write(
            "a/Cargo.toml",
            "[package]\nname = \"a\"\nedition = \"2024\"\n[dependencies]\nb = { path = \"../crates/b\" }\n",
        );
        fixture.write("a/src/lib.rs", "");
        fixture.write(
            "crates/b/Cargo.toml",
            "[package]\nname = \"b\"\nedition = \"2024\"\n",
        );
        fixture.write("crates/b/src/lib.rs", "");
        fixture.write(
            "tests/data/Cargo.toml",
            "[package]\nname = \"not-a-member\"\n",
        );
        let crates = workspace_crates(fixture.root()).unwrap();
        assert_eq!(
            crates,
            [krate("a", "a", &["b"]), krate("b", "crates/b", &[])]
        );
    }
}
