//! The runner pin of a CI run (S13): `verify --ci` in a project that installs the runner
//! (`[harness] crate_dir = ""`) refuses a binary whose version is not `[project]
//! runner_version`, so CI never judges with a runner other than the pinned one.

use crate::config::project::Project;
use crate::exit::HarnessError;

/// The version of this binary.
pub(super) const RUNNING: &str = env!("CARGO_PKG_VERSION");

/// Use the same revision as the core checks. On first adoption only the
/// branch has a project file, so keep its pin.
pub(super) fn check_preview(root: &std::path::Path, base: &str) -> Result<(), HarnessError> {
    let head = Project::load(root)?;
    if crate::git::has_path(root, base, crate::config::project::FILE)? {
        check(&Project::load_trusted(root, Some(base), &head)?, RUNNING)
    } else {
        check(&head, RUNNING)
    }
}

/// [`check`] on the project at `root` with its trust-bearing keys (`[harness]`, `[project]
/// runner_version`) from the trusted copy: the merge base with `default_branch`, else with the
/// default branch the checkout names (ruling R-80). A branch cannot drop the pin it runs under.
///
/// # Errors
///
/// As [`check`], and the error of loading the project or of git.
pub(super) fn check_root(
    root: &std::path::Path,
    default_branch: Option<&str>,
    running: &str,
) -> Result<(), HarnessError> {
    let project = crate::config::project::trusted::load(root, default_branch)?;
    check(&project, running)
}

/// Refuses `running` when the project installs the runner and pins another version. A
/// project with a harness crate, or with no pin, passes.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] with the install line of the pinned runner.
pub(super) fn check(project: &Project, running: &str) -> Result<(), HarnessError> {
    if !project.harness.crate_dir.trim_matches('/').is_empty() {
        return Ok(());
    }
    let Some(pinned) = project
        .project
        .runner_version
        .as_deref()
        .map(str::trim)
        .filter(|pinned| !pinned.is_empty())
    else {
        return Ok(());
    };
    if pinned.trim_start_matches('v') == running {
        return Ok(());
    }
    Err(HarnessError::Environment {
        what: format!(
            "the runner is {running}, but harness/project.toml pins runner_version {pinned}"
        ),
        install: crate::sync::ci::install_line(project),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project(crate_dir: &str, pinned: Option<&str>) -> Project {
        let mut project = Project::default();
        project.harness.crate_dir = crate_dir.to_owned();
        project.project.runner_version = pinned.map(str::to_owned);
        project
    }

    #[test]
    fn a_ci_run_refuses_a_runner_other_than_the_pin() {
        let error = check(&project("", Some("0.2.0")), "0.1.0").unwrap_err();
        assert_eq!(error.exit_code(), crate::exit::ExitCode::Environment);
        assert!(error.to_string().contains("0.2.0"), "{error}");
        check(&project("", Some("0.1.0")), "0.1.0").unwrap();
        check(&project("", Some("v0.1.0")), "0.1.0").unwrap();
    }

    /// S13: the pin comes from the trusted copy, so a branch that deletes `runner_version` or
    /// names a harness crate is still held to the merge base's pin.
    #[test]
    fn a_branch_cannot_drop_the_pin() {
        let fixture = crate::fixture::Fixture::new("runner_pin_trusted");
        let pinned = "version = 1\n[project]\nrunner_version = \"0.2.0\"\n\
                      [workspace]\nvcs = \"git\"\ndefault_branch = \"main\"\n\
                      [harness]\ncrate = \"\"\ncrate_dir = \"\"\n";
        fixture.write(crate::config::project::FILE, pinned);
        fixture.git_init();
        fixture.commit("base");
        fixture.git(&["switch", "--quiet", "-c", "feat/x"]);
        fixture.write(
            crate::config::project::FILE,
            "version = 1\n[workspace]\nvcs = \"git\"\ndefault_branch = \"main\"\n\
             [harness]\ncrate = \"xtask\"\ncrate_dir = \"xtask\"\n",
        );
        fixture.commit("drop the pin");
        let error = check_root(fixture.root(), Some("main"), "0.1.0").unwrap_err();
        assert!(error.to_string().contains("0.2.0"), "{error}");
    }

    #[test]
    fn a_harness_crate_or_no_pin_passes() {
        check(&project("xtask", Some("0.2.0")), "0.1.0").unwrap();
        check(&project("", None), "0.1.0").unwrap();
        check(&project("", Some("")), "0.1.0").unwrap();
    }
}
