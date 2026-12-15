//! Location of one nextest report within its invocation's store.

use super::{Action, JUNIT_PATH, NEXTEST_JUNIT};

/// A checked profile and its `JUnit` filename, relative to a private store.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NextestReport(String);

impl NextestReport {
    pub(super) fn from_action(
        id: &str,
        parser: &str,
        action: &Action,
    ) -> Result<Option<Self>, String> {
        let Action::Program { args, .. } = action else {
            return Ok(None);
        };
        let mut bindings = args
            .iter()
            .enumerate()
            .filter(|(_, arg)| *arg == NEXTEST_JUNIT);
        let Some((index, _)) = bindings.next() else {
            return Ok(None);
        };
        if matches!(parser, "test" | "test-all")
            && bindings.next().is_none()
            && args[..index]
                .last()
                .is_some_and(|arg| arg == "--tool-config-file")
            && !args[..index].iter().any(|arg| arg == "--")
            && !args.iter().any(|arg| arg == JUNIT_PATH)
            && let Some(profile) = profile_name(args)
        {
            return Ok(Some(Self(format!("{profile}/junit.xml"))));
        }
        Err(format!(
            "nextest-junit: step `{id}` needs one nextest report source\n\
            help: use `--profile NAME --tool-config-file {NEXTEST_JUNIT}` with the test or test-all parser. Use ASCII letters, digits, underscores or hyphens. Do not start with a hyphen"
        ))
    }

    /// The report path relative to the per-invocation store.
    #[must_use]
    pub fn path(&self) -> &str {
        &self.0
    }
}

/// The profile becomes a directory name. Accept one explicit, literal component.
fn profile_name(args: &[String]) -> Option<&str> {
    let mut options = args.iter().take_while(|arg| *arg != "--");
    let mut profile = None;
    while let Some(arg) = options.next() {
        if arg.starts_with("-P") || arg.starts_with("--profile=") {
            return None;
        }
        if arg == "--profile" && profile.replace(options.next()?.as_str()).is_some() {
            return None;
        }
    }
    let name = profile?;
    if name.is_empty()
        || name.starts_with('-')
        || !name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
    {
        return None;
    }
    Some(name)
}
