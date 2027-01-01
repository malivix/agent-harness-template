//! The `Scope` type.

use serde::Deserialize;

/// Which files an answer of a row is about. The engine fills the coverage of the row from it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    /// The changed files.
    Change,
    /// The changed files and those that use them or are used by them.
    Users,
    /// All files.
    Project,
    /// Project declarations and settings as a whole. A finding can predate
    /// the change, but its evidence does not require the project source files.
    Declared,
    /// The items that a program was asked to look at. The adapter answers for the base as well,
    /// and the engine makes the coverage of both sides from its answer.
    Evidence,
    /// The run itself, its records or the change as a whole. No file is in scope, and the
    /// coverage of each side is `SideCoverage::of_run`.
    Run,
}
