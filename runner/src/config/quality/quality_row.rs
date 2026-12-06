//! The `QualityRow` type of the `quality` module, in its own file (CODE-13).

use super::{Direction, Mode, Stage};

/// One row of `harness/quality.toml`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QualityRow {
    /// The measure ID, such as `QM-01`, with an optional part after a dot.
    pub qm: String,
    /// The gate step that measures it.
    pub step: String,
    /// The tier text of the catalogue row, such as `fast`.
    pub tier: String,
    /// Gate or report, for the history record.
    pub mode: Mode,
    /// The stage of the row.
    pub stage: Stage,
    /// The threshold text of the catalogue row, such as `0`.
    pub threshold: String,
    /// Which way the value gets better.
    pub direction: Direction,
    /// The tool that measures it, as the catalogue names it.
    pub tool: String,
}
