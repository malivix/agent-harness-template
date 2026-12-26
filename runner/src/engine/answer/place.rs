//! The `Place` type.

use std::path::Path;
use std::sync::Arc;

use super::{Gap, LineRange, Reason};

/// Where a finding or a value stands. It holds its own text, so an [`Outcome`](super::Outcome)
/// can be printed after the project is gone.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub struct Place {
    /// The path below the root, shared with the source file. `None` for the whole project.
    pub path: Option<Arc<Path>>,
    /// The lines, or `None` for the whole file.
    pub lines: Option<LineRange>,
    /// The function, type, module or item.
    pub name: Option<Arc<str>>,
}

impl Place {
    /// The whole project.
    #[must_use]
    pub fn project() -> Self {
        Self::default()
    }

    /// Lines of a file.
    #[must_use]
    pub fn lines(path: &Arc<Path>, lines: LineRange) -> Self {
        Self {
            path: Some(Arc::clone(path)),
            lines: Some(lines),
            name: None,
        }
    }

    /// The same place with the name of what stands there.
    #[must_use]
    pub fn named(mut self, name: &str) -> Self {
        self.name = Some(Arc::from(name));
        self
    }

    /// A gap at this place.
    #[must_use]
    pub fn gap(&self, reason: Reason) -> Gap {
        match &self.path {
            Some(path) => Gap {
                path: Arc::clone(path),
                lines: self.lines,
                reason,
            },
            None => Gap::whole(reason),
        }
    }
}
