//! `harness trust`: a person pins the policy of a project with no version control (design
//! D-4, ruling R-31). It records the sha256 of the files of [`crate::trust::FILES`] in the
//! user's config folder; a no-VCS `verify` then says whether they still match.
//!
//! Only a person at a terminal runs it (ruling R-9's test): the pin decides which policy
//! judges the agents, so an agent run cannot make it.

use super::Report;
use super::init::{Who, who};
use crate::exit::{ExitCode, HarnessError};

pub(super) const USAGE: &str = "usage: harness trust";

/// Runs `trust` in the current project.
///
/// # Errors
///
/// Returns [`HarnessError::Usage`] for an argument or an agent run, and
/// [`HarnessError::Environment`] when there is no config folder or the pin cannot be written.
pub(super) fn run(args: &[String]) -> Result<Report, HarnessError> {
    if let Some(arg) = args.first() {
        return Err(HarnessError::Usage(format!(
            "unknown argument `{arg}`\n{USAGE}"
        )));
    }
    if who() != Who::Person {
        return Err(HarnessError::Usage(
            "harness trust is for a person at a terminal: it pins the policy that judges \
             agents, so an agent run cannot make it"
                .to_owned(),
        ));
    }
    let root = crate::repo::toplevel()?;
    let home = crate::trust::process_config_home().ok_or_else(|| HarnessError::Environment {
        what: "no user config folder for the pin".to_owned(),
        install: "set HOME or XDG_CONFIG_HOME to an absolute folder".to_owned(),
    })?;
    let path = crate::trust::write(&home, &root)?;
    Ok(Report {
        lines: vec![format!(
            "trust: pinned {} in {}",
            crate::trust::FILES.join(", "),
            path.display()
        )],
        code: ExitCode::Success,
    })
}
