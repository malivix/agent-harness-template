//! The `Issue` type of the `tree` module, in its own file (CODE-13).

use std::path::PathBuf;

use super::IssueKind;
use crate::record::Finding;

/// A part of the tree the checks cannot read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Issue {
    /// The file that holds it.
    pub path: PathBuf,
    /// Its 1-based line.
    pub line: Option<u32>,
    /// What it is.
    pub kind: IssueKind,
    /// What the source says, such as the `#[path]` value.
    pub detail: String,
}

impl Issue {
    /// The finding of the issue on the measure `qm`, with `suffix` after the message, such as
    /// the crate the issue sits in.
    #[must_use]
    pub fn finding(&self, qm: &str, suffix: &str) -> Finding {
        Finding {
            qm: qm.to_owned(),
            path: Some(self.path.clone()),
            line: self.line,
            value: None,
            limit: None,
            message: format!("{}{suffix}", self.message()),
            fix: self.kind.fix().to_owned(),
        }
    }

    /// What is wrong, in one clause.
    #[must_use]
    pub fn message(&self) -> String {
        match self.kind {
            IssueKind::PathOutside => {
                format!("`#[path = \"{}\"]` leaves the crate folder", self.detail)
            }
            IssueKind::PathNotRust => {
                format!("`#[path = \"{}\"]` is not a .rs file", self.detail)
            }
            IssueKind::Include => format!("`{}` pulls code the check cannot read", self.detail),
            IssueKind::MacroMod => format!("`mod {};` sits inside a macro", self.detail),
            IssueKind::Unresolved => {
                format!(
                    "`mod {};` has a path attribute but no file was found",
                    self.detail
                )
            }
        }
    }
}
