//! The `Kind` type.

/// What the rows of a table are about.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Kind {
    /// Commits with their files.
    Commits,
    /// The changed lines of commits.
    CommitLines,
    /// Dated lists from outside.
    Outside,
}

impl Kind {
    /// The number in the head of a table. 3, 4 and 6 are kept for later.
    #[must_use]
    pub fn number(self) -> u32 {
        match self {
            Self::Commits => 1,
            Self::CommitLines => 2,
            Self::Outside => 5,
        }
    }

    /// The version of the bytes of a row. Whoever changes them raises it.
    #[must_use]
    pub fn version(self) -> u32 {
        match self {
            // 2 names the parents and joins the addresses of one person.
            Self::Commits => 2,
            Self::CommitLines | Self::Outside => 1,
        }
    }

    /// The name of its folder. The version is in it, so another runner keeps its own rows.
    #[must_use]
    pub fn folder(self) -> String {
        let name = match self {
            Self::Commits => "commits",
            Self::CommitLines => "commit-lines",
            Self::Outside => "outside",
        };
        format!("{name}-{}", self.version())
    }
}
