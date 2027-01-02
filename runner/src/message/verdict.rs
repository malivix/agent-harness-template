//! The `Verdict` type of the `message` module, in its own file (CODE-13).

use std::time::Duration;

use super::{count, plain};

/// How a run ended.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Ending {
    /// Checks ran, and their results count.
    #[default]
    Judged,
    /// They ran, and the run ends with 0 whatever they found.
    OnlyReported,
    /// No check could start, for this reason.
    DidNotRun(String),
    /// The run was stopped, for this reason.
    DidNotFinish(String),
}

/// The last line of a run: the result and the name of each failed check. It is never cut.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Verdict {
    /// How the run ended.
    pub ending: Ending,
    /// The failed checks, each with a few words, such as `2 findings`.
    pub failed: Vec<(String, String)>,
    /// The checks with findings that do not block, each with their number.
    pub warned: Vec<(String, String)>,
    /// The checks that somebody asked for and that did not run.
    pub not_run: Vec<String>,
    /// The tool of at least one of them is missing, so the run does not end with 0.
    pub has_missing_tools: bool,
    /// At least one explicitly requested gate returned no result.
    pub required_unanswered: bool,
    /// How many checks passed, with or without warnings.
    pub passed: usize,
    /// How long the run took.
    pub wall: Duration,
}

impl Verdict {
    /// The verdict of a run in which no check started.
    #[must_use]
    pub fn did_not_run(why: impl Into<String>) -> Self {
        Self {
            ending: Ending::DidNotRun(why.into()),
            ..Self::default()
        }
    }

    /// The line. `error: ` stands before it exactly when the run does not end with 0.
    #[must_use]
    pub fn line(&self) -> String {
        let (what, why) = match &self.ending {
            Ending::DidNotRun(why) => ("did not run", why),
            Ending::DidNotFinish(why) => ("did not finish", why),
            Ending::Judged | Ending::OnlyReported => return plain(&self.judged()),
        };
        let mut line = format!("error: verify {what}: {why}");
        if !self.failed.is_empty() {
            line = format!("{line}; failed before that: {}", named_list(&self.failed));
        }
        plain(&line)
    }

    fn judged(&self) -> String {
        let wall = self.wall.as_secs_f64();
        let passed = format!("{} passed in {wall:.1} s", count(self.passed, "check"));
        let left = self.not_run.join(", ");
        if !self.failed.is_empty() {
            let (start, end) = if self.ending == Ending::OnlyReported {
                ("", "; `--report-only` ends with 0")
            } else {
                ("error: ", "")
            };
            let failed = named_list(&self.failed);
            let left = match self.not_run.len() {
                0 => String::new(),
                number => format!("; {number} did not run ({left})"),
            };
            return format!("{start}verify failed: {failed}; {passed}{left}{end}");
        }
        if !self.not_run.is_empty() {
            let number = count(self.not_run.len(), "check");
            let is_red = (self.has_missing_tools || self.required_unanswered)
                && self.ending != Ending::OnlyReported;
            let start = if is_red { "error: " } else { "" };
            return format!("{start}verify incomplete: {number} did not run ({left}); {passed}");
        }
        let ran = format!("{} in {wall:.1} s", count(self.passed, "check"));
        if self.warned.is_empty() {
            return format!("verify passed: {ran}");
        }
        let warned = named_list(&self.warned);
        format!("verify passed with warnings: {warned}; {ran}")
    }

    /// The checks with findings that do not block, as in the last line.
    pub(super) fn warned(&self) -> String {
        named_list(&self.warned)
    }
}

/// `lint (1 finding), test (3 of 40 tests)`.
#[must_use]
pub fn named_list(checks: &[(String, String)]) -> String {
    let named = checks
        .iter()
        .map(|(check, what)| format!("{check} ({what})"));
    named.collect::<Vec<_>>().join(", ")
}
