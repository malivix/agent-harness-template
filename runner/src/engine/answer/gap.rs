//! The `Gap` type.

use std::cmp::Ordering;
use std::path::Path;
use std::sync::Arc;

use super::{LineRange, Reason};
use crate::counted;

/// A place that could not be judged, and why.
#[derive(Clone, Debug, Eq)]
pub struct Gap {
    /// The path below the root. Empty when the gap is not about one file. All rows of a file
    /// share the text of its path.
    pub path: Arc<Path>,
    /// The lines, or `None` for the whole file.
    pub lines: Option<LineRange>,
    /// Why.
    pub reason: Reason,
}

impl Ord for Gap {
    fn cmp(&self, other: &Self) -> Ordering {
        counted::add(1);
        let key = |gap: &Self| (gap.lines, gap.reason);
        let paths = self.path.cmp(&other.path);
        paths.then_with(|| key(self).cmp(&key(other)))
    }
}

impl PartialOrd for Gap {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl PartialEq for Gap {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other).is_eq()
    }
}

impl Gap {
    /// A whole file that was not read.
    #[must_use]
    pub fn file(path: &Arc<Path>, reason: Reason) -> Self {
        Self {
            path: Arc::clone(path),
            lines: None,
            reason,
        }
    }

    /// A gap that belongs to no file, such as a missing tool.
    #[must_use]
    pub fn whole(reason: Reason) -> Self {
        Self {
            path: Arc::from(Path::new("")),
            lines: None,
            reason,
        }
    }

    /// True when the gap can hide something at these lines of `path`.
    #[must_use]
    pub fn touches(&self, path: &Path, lines: Option<LineRange>) -> bool {
        counted::add(1);
        let nowhere = self.path.as_os_str().is_empty();
        let same_lines = match (self.lines, lines) {
            (Some(own), Some(other)) => own.touches(other),
            _ => true,
        };
        nowhere || (&*self.path == path && same_lines)
    }
}
