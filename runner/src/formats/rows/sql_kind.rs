//! The `SqlKind` type.

/// What a statement does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum SqlKind {
    /// It makes a table, an index or a view.
    Create,
    /// It changes a table.
    Alter,
    /// It removes something.
    Drop,
    /// It reads.
    Select,
    /// It adds rows.
    Insert,
    /// It changes rows.
    Update,
    /// It removes rows.
    Delete,
    /// Anything else.
    Other,
}
