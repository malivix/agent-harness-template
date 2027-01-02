//! The `Shape` type of the `message` module, in its own file (CODE-13).

/// The most lines of a run (QM-102, owner decision 2026-11-30).
pub const RUN_LINES: usize = 40;

/// The most bytes of a run.
pub const RUN_BYTES: usize = 6_000;

/// The most names of tests in one list.
pub(super) const NAMES: usize = 20;

/// How much of a run is shown. Each shape leaves out what those before it do, and more. The first
/// one that fits is taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Shape {
    /// All, with the source line of each problem.
    Full,
    /// Without source lines. The problems of a check stand together, and equal helps are there once.
    Tight,
    /// One place for each warning.
    FewPlaces,
    /// The warnings on one line.
    NoWarnings,
    /// No warning and no note at the end.
    NoNotes,
    /// No reasons: no note and nothing that a tool printed.
    NoReasons,
    /// The first problem of each check.
    FirstOnly,
    /// No blank lines or help. Keep the individual log references.
    NoHelp,
    /// One reference to the run folder instead of a line per check.
    SharedLog,
    /// Only what is never cut: each failed check with its first problem, and the last line.
    Bare,
}

impl Shape {
    pub(super) const ALL: [Self; 10] = [
        Self::Full,
        Self::Tight,
        Self::FewPlaces,
        Self::NoWarnings,
        Self::NoNotes,
        Self::NoReasons,
        Self::FirstOnly,
        Self::NoHelp,
        Self::SharedLog,
        Self::Bare,
    ];

    /// True when `lines` are short enough for one run.
    pub(super) fn fits(lines: &[String]) -> bool {
        let bytes: usize = lines.iter().map(|line| line.len() + 1).sum();
        lines.len() <= RUN_LINES && bytes <= RUN_BYTES
    }
}
