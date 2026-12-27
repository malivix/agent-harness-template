//! The `Finished` type of the `profile` module, in its own file (CODE-13).

use std::path::PathBuf;

use super::Line;

/// What the end of a run says about the measures.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Finished {
    /// The findings to show, the strongest first.
    pub found: Vec<Line>,
    /// How many of them, from the start, the change made worse. Nobody knows it of the others.
    pub worse: usize,
    /// How many findings of weak measures only the profile has.
    pub weak: usize,
    /// The measures without an answer and the files that were not read, as one sentence.
    pub doubt: Option<String>,
    /// What went wrong with the measures themselves.
    pub faults: Vec<String>,
    /// The page with every measure.
    pub profile: Option<PathBuf>,
    /// The file with all of `found`.
    pub log: Option<PathBuf>,
}
