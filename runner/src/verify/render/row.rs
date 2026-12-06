//! The `Row` type of the `render` module, in its own file (CODE-13).

use super::RowKind;

/// One row of the output.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    /// The step ID.
    pub id: String,
    /// The kind of row.
    pub kind: RowKind,
    /// The summary first, then the detail lines.
    pub lines: Vec<String>,
}
