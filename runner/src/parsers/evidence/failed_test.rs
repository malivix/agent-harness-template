//! The `FailedTest` type of the `evidence` module, in its own file (CODE-13).

use super::Cause;

/// A test that failed, or a fault that stopped tests before they had a name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FailedTest {
    /// Its name, as its runner takes it. Empty for a fault that belongs to no test, such as a
    /// package that does not build.
    pub name: String,
    /// Where and why.
    pub cause: Cause,
}

impl FailedTest {
    /// The words of its finding.
    #[must_use]
    pub fn message(&self) -> String {
        let reason = &self.cause.reason;
        match (self.name.is_empty(), reason.is_empty()) {
            (true, _) => reason.clone(),
            (false, true) => format!("test {} failed", self.name),
            (false, false) => format!("test {} failed: {reason}", self.name),
        }
    }

    /// The name, the place and the reason on one line, below a title that says that it failed.
    #[must_use]
    pub fn line(&self) -> String {
        let place = self.cause.path.as_deref().map(crate::walk::path_text);
        let line = self.cause.line.map(|line| format!(":{line}"));
        let line = line.unwrap_or_default();
        let place = place.map(|path| format!(" ({path}{line})"));
        let head = format!("{}{}", self.name, place.unwrap_or_default());
        match (head.trim(), self.cause.reason.as_str()) {
            (head, "") => head.to_owned(),
            ("", reason) => reason.to_owned(),
            (head, reason) => format!("{head}: {reason}"),
        }
    }
}
