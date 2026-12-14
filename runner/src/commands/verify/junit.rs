//! Reserve an output file for one `JUnit` invocation.

use std::path::Path;

use crate::config::gates::{JUNIT_PATH, Step};
use crate::exit::HarnessError;

/// Reject separators before any report, log or record uses the expanded ID.
pub(super) fn check_id(step: &Step) -> Result<(), HarnessError> {
    if step.parse.parser.as_deref() == Some("junit")
        && step.parse.report.is_none()
        && (step.id.contains(['/', '\\', ':']) || step.id.chars().any(char::is_control))
    {
        return Err(super::config(
            "junit-path: the unit name cannot be a file component\n\
             help: use a unit name without slashes, colons or control characters"
                .to_owned(),
        ));
    }
    Ok(())
}

/// Bind only a configured argument. Unit names inserted later are literal.
pub(super) fn prepare(
    args: &mut [String],
    run_dir: &Path,
    id: &str,
) -> Result<Option<String>, HarnessError> {
    let Some(index) = args.iter().position(|arg| arg == JUNIT_PATH) else {
        return Ok(None);
    };
    let folder = run_dir.join(format!(".junit-{id}"));
    let failure = |error| HarnessError::Environment {
        what: format!("junit-path: cannot reserve `{}`: {error}", folder.display()),
        install: "use a writable run folder and retry in a fresh run".to_owned(),
    };
    let absolute = std::path::absolute(&folder).map_err(failure)?;
    let path = absolute.join("report.xml");
    let path = path.to_str().ok_or_else(|| HarnessError::Environment {
        what: "junit-path: the run folder is not valid UTF-8".to_owned(),
        install: "use a checkout path in UTF-8".to_owned(),
    })?;
    std::fs::create_dir(absolute).map_err(failure)?;
    path.clone_into(&mut args[index]);
    Ok(Some(path.to_owned()))
}

/// A link to another attempt is not evidence for this invocation.
pub(super) fn regular(path: &Path) -> bool {
    let Some(parent) = path.parent() else {
        return false;
    };
    if !parent.symlink_metadata().is_ok_and(|info| info.is_dir()) {
        return false;
    }
    let Ok(info) = path.symlink_metadata() else {
        return false;
    };
    #[cfg(unix)]
    if std::os::unix::fs::MetadataExt::nlink(&info) != 1 {
        return false;
    }
    info.is_file()
}
