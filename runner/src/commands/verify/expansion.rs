//! The `Expansion` type of the `verify` module, in its own file (CODE-13).

use std::path::{Path, PathBuf};

use crate::config::architecture::Architecture;
use crate::config::gates::{Action, PackageFilter};
use crate::exit::HarnessError;
use crate::git;
use crate::verify::plan::{PlannedStep, Verdict};

/// The values of the whole-argument placeholders of harness.md section 6.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Expansion {
    /// The changed crates, for `{packages}`.
    pub packages: Vec<String>,
    /// The changed crates with a library target, for `{packages}` under
    /// `packages = "lib"`.
    pub lib_packages: Vec<String>,
    /// The crates with `core = true`, for `{core_packages}`.
    pub core_packages: Vec<String>,
    /// The file that holds `git diff <merge-base>`, for `{diff_file}`.
    pub diff_file: Option<PathBuf>,
    /// The argv of one package in `{packages}` and `{core_packages}`, with `{name}` and
    /// `{path}` in it (`[repo] package_arg`). Empty means cargo's `-p {name}`.
    pub package_arg: Vec<String>,
    /// The folder of each package, for `{path}` in [`Self::package_arg`].
    pub package_dirs: Vec<(String, String)>,
}

/// The package inputs of [`expansion`]: the changed packages, those with a library target,
/// and how `{packages}` renders one package.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct PackageInputs {
    /// The changed packages.
    pub packages: Vec<String>,
    /// The changed packages with a library target.
    pub lib_packages: Vec<String>,
    /// `[repo] package_arg`, or empty for cargo's `-p {name}`.
    pub package_arg: Vec<String>,
    /// The folder of each package.
    pub package_dirs: Vec<(String, String)>,
}

/// The placeholder values the planned steps need. The diff file and the core crates are
/// read only when a step that runs names them.
pub(super) fn expansion(
    root: &Path,
    run_dir: &Path,
    planned: &[PlannedStep],
    inputs: PackageInputs,
    merge_base: Option<&str>,
) -> Result<Expansion, HarnessError> {
    let PackageInputs {
        packages,
        lib_packages,
        package_arg,
        package_dirs,
    } = inputs;
    let names = |placeholder: &str| {
        planned.iter().any(|entry| {
            entry.verdict == Verdict::Run
                && matches!(&entry.step.action, Action::Program { args, .. }
                    if args.iter().any(|arg| arg == placeholder))
        })
    };
    let core_packages = if names("{core_packages}") {
        let architecture = Architecture::load(root)?;
        architecture
            .core_crates()
            .into_iter()
            .map(str::to_owned)
            .collect()
    } else {
        Vec::new()
    };
    let diff_file = match merge_base {
        Some(base) if names("{diff_file}") => {
            let path = run_dir.join("diff.patch");
            std::fs::write(&path, git::diff(root, base)?).map_err(|error| {
                HarnessError::Environment {
                    what: format!("cannot write {}: {error}", path.display()),
                    install: "check that the checkout folder is writable".to_owned(),
                }
            })?;
            Some(path)
        }
        Some(_) | None => None,
    };
    Ok(Expansion {
        packages,
        lib_packages,
        core_packages,
        diff_file,
        package_arg,
        package_dirs,
    })
}

impl Expansion {
    /// Borrow the selected names. A per-unit run needs only one of them.
    pub(super) fn selected(&self, filter: PackageFilter) -> &[String] {
        match filter {
            PackageFilter::All => &self.packages,
            PackageFilter::Lib => &self.lib_packages,
        }
    }

    /// Keep the first directory of each package, as in the direct lookup.
    pub(super) fn folders(&self) -> std::collections::BTreeMap<&str, &str> {
        self.package_dirs
            .iter()
            .rev()
            .map(|(name, dir)| (name.as_str(), dir.as_str()))
            .collect()
    }
}

/// The placeholder values of a step with the package filter `filter`: under
/// [`PackageFilter::Lib`], `{packages}` names only the library crates.
#[must_use]
pub fn step_expansion(expansion: &Expansion, filter: PackageFilter) -> Expansion {
    match filter {
        PackageFilter::All => expansion.clone(),
        PackageFilter::Lib => Expansion {
            packages: expansion.lib_packages.clone(),
            ..expansion.clone()
        },
    }
}

/// Expands each whole-argument placeholder of `args`.
#[must_use]
pub fn expand(args: &[String], expansion: &Expansion) -> Vec<String> {
    expand_for(args, expansion, &expansion.packages, &expansion.folders())
}

/// Interpret placeholders in the configured arguments once. Values supplied
/// by a unit are literal data, even when they look like another placeholder.
pub(super) fn expand_for(
    args: &[String],
    expansion: &Expansion,
    packages: &[String],
    folders: &std::collections::BTreeMap<&str, &str>,
) -> Vec<String> {
    let flags = |names: &[String]| -> Vec<String> {
        names
            .iter()
            .flat_map(|name| package_words(expansion, name, folders))
            .collect()
    };
    args.iter()
        .flat_map(|arg| match arg.as_str() {
            "{packages}" => flags(packages),
            "{core_packages}" => flags(&expansion.core_packages),
            "{diff_file}" => expansion
                .diff_file
                .iter()
                .map(|path| path.display().to_string())
                .collect(),
            _ => vec![arg.clone()],
        })
        .collect()
}

/// The words of the package `name` in `{packages}`: `-p <name>`, or `[repo] package_arg` with
/// `{name}` and `{path}` replaced.
fn package_words(
    expansion: &Expansion,
    name: &str,
    folders: &std::collections::BTreeMap<&str, &str>,
) -> Vec<String> {
    if expansion.package_arg.is_empty() {
        return vec!["-p".to_owned(), name.to_owned()];
    }
    let path = folders.get(name).copied().unwrap_or(name);
    expansion
        .package_arg
        .iter()
        .map(|word| {
            word.split("{path}")
                .map(|part| part.replace("{name}", name))
                .collect::<Vec<_>>()
                .join(path)
        })
        .collect()
}
