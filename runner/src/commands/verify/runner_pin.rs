//! The runner pin (S13): a run with another version than `[project] runner_version` says so in one
//! line and goes on. A runner that cannot read the files of the project stops on them anyway, and
//! CI installs the pinned version.

use std::path::Path;

use crate::config::project::{self, HarnessCrate, Project};

/// The version of this binary.
pub(crate) const RUNNING: &str = env!("CARGO_PKG_VERSION");

/// Says that `running` is not the version that the project pins. A project with a harness crate,
/// or with no pin, has nothing to say.
pub(crate) fn warning(project: &Project, running: &str) -> Option<String> {
    let pinned = project.project.runner_version.as_deref();
    said(&project.harness.crate_dir, pinned, running)
}

/// [`warning`] for the checkout `root`, also when this runner cannot read all of the project file:
/// the other version is then the likely reason.
pub(crate) fn warning_at(root: &Path) -> Option<String> {
    let text = std::fs::read_to_string(root.join(project::FILE)).ok()?;
    let table: toml::Table = text.parse().ok()?;
    let read = |table_name: &str, key: &str| table.get(table_name)?.get(key)?.as_str();
    let usual = HarnessCrate::default().crate_dir;
    let crate_dir = read("harness", "crate_dir").unwrap_or(&usual);
    said(crate_dir, read("project", "runner_version"), RUNNING)
}

fn said(crate_dir: &str, pinned: Option<&str>, running: &str) -> Option<String> {
    let has_crate = !crate_dir.trim_matches('/').is_empty();
    let pinned = pinned.unwrap_or_default().trim();
    if has_crate || pinned.is_empty() || pinned.trim_start_matches('v') == running {
        return None;
    }
    Some(format!(
        "the runner is {running}, but harness/project.toml pins runner_version {pinned}"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::Fixture;

    /// A key that only a newer runner knows must not hide why it is not known.
    #[test]
    fn a_project_file_of_another_version_still_gets_the_warning() {
        let fixture = Fixture::new("pin_warning_of_an_unknown_file");
        let text = |rest: &str| format!("[project]\nrunner_version = \"99.0.0\"\n{rest}");
        fixture.write(
            project::FILE,
            &text("new_key = 1\n[harness]\ncrate_dir = \"\"\n"),
        );
        assert!(warning_at(fixture.root()).unwrap().contains("99.0.0"));
        fixture.write(project::FILE, &text(""));
        assert_eq!(warning_at(fixture.root()), None);
        fixture.write(project::FILE, "not toml");
        assert_eq!(warning_at(fixture.root()), None);
    }

    #[test]
    fn only_another_version_than_the_pin_gets_a_warning() {
        let said = |crate_dir: &str, pinned: Option<&str>| {
            let mut project = Project::default();
            project.harness.crate_dir = crate_dir.to_owned();
            project.project.runner_version = pinned.map(str::to_owned);
            warning(&project, "0.1.0")
        };
        assert!(said("", Some("0.2.0")).unwrap().contains("0.2.0"));
        for (crate_dir, pinned) in [
            ("", Some("0.1.0")),
            ("", Some("v0.1.0")),
            ("", Some("")),
            ("", None),
            ("xtask", Some("0.2.0")),
        ] {
            assert_eq!(said(crate_dir, pinned), None, "{crate_dir} {pinned:?}");
        }
    }
}
