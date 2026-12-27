//! The `ChangedFile` type.

use std::path::Path;
use std::sync::Arc;

use super::ChangeStatus;
use crate::engine::answer::LineRange;

/// A file that differs from the first merge base.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChangedFile {
    /// Its path now. For a deleted file, the path it had.
    pub path: Arc<Path>,
    /// The path it had, when that was another one.
    pub old_path: Option<Arc<Path>>,
    /// What happened.
    pub status: ChangeStatus,
    /// Lines of the new text that the old one does not have, rising.
    pub added: Vec<LineRange>,
    /// Lines of the old text that the new one does not have, rising.
    pub removed: Vec<LineRange>,
}

impl ChangedFile {
    /// True when the change wrote one of these lines of the new text.
    #[must_use]
    pub fn touches(&self, lines: LineRange) -> bool {
        // The ranges rise, so only the first one that does not end before `lines` can touch it.
        let next = self.added.partition_point(|range| range.last < lines.first);
        self.added
            .get(next)
            .is_some_and(|range| range.touches(lines))
    }
}
