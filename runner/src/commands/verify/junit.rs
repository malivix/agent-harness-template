//! Reserve an output file for one `JUnit` invocation.

use std::path::Path;

use crate::checks::ParserFn;
use crate::config::gates::{Action, JUNIT_PATH, NEXTEST_JUNIT, Step, nextest_profile};
use crate::exit::HarnessError;
use crate::parsers;

/// Reject separators before any report, log or record uses the expanded ID.
pub(super) fn check_id(step: &Step) -> Result<(), HarnessError> {
    if let Action::Program { args, .. } = &step.action
        && args
            .iter()
            .any(|arg| matches!(arg.as_str(), JUNIT_PATH | NEXTEST_JUNIT))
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
    let Some(index) = args
        .iter()
        .position(|arg| matches!(arg.as_str(), JUNIT_PATH | NEXTEST_JUNIT))
    else {
        return Ok(None);
    };
    let folder = run_dir.join(format!(".junit-{id}"));
    let failure = |error| HarnessError::Environment {
        what: format!("junit-path: cannot reserve `{}`: {error}", folder.display()),
        install: "use a writable run folder and retry in a fresh run".to_owned(),
    };
    let absolute = std::path::absolute(&folder).map_err(failure)?;
    let utf8 = || HarnessError::Environment {
        what: "junit-path: the run folder is not valid UTF-8".to_owned(),
        install: "use a checkout path in UTF-8".to_owned(),
    };
    let store = absolute.to_str().ok_or_else(utf8)?;
    std::fs::create_dir(&absolute).map_err(failure)?;
    let path = if args[index] == NEXTEST_JUNIT {
        let profile = nextest_profile(args).ok_or_else(|| {
            super::config("nextest-junit: missing profile\nhelp: pass --profile NAME".to_owned())
        })?;
        let path = absolute.join(profile).join("junit.xml");
        let config = absolute.join("nextest.toml");
        let dir = toml::Value::String(store.to_owned());
        std::fs::write(&config, format!("[store]\ndir = {dir}\n")).map_err(failure)?;
        args[index] = format!("harness:{}", config.display());
        path
    } else {
        let path = absolute.join("report.xml");
        args[index] = path.display().to_string();
        path
    };
    Ok(Some(path.display().to_string()))
}

/// A missing report must retain the selected parser's exit diagnostics.
pub(super) fn parser(step: &Step, path: &Path, selected: ParserFn) -> ParserFn {
    let (levels, missing): (usize, ParserFn) = match step.parse.parser_of(&step.id) {
        "test" | "test-all" => (2, parsers::test::missing),
        _ => (1, parsers::generic::missing_junit),
    };
    if regular(path, levels) {
        selected
    } else {
        missing
    }
}

/// A link to another attempt is not evidence for this invocation.
fn regular(path: &Path, levels: usize) -> bool {
    let mut ancestors = path.ancestors().skip(1);
    for _ in 0..levels {
        let Some(parent) = ancestors.next() else {
            return false;
        };
        if !parent.symlink_metadata().is_ok_and(|info| info.is_dir()) {
            return false;
        }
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
