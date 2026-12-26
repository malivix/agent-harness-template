//! The `Visibility` type.

/// Who can use an item, as its own file says. A module around it can narrow it further.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Visibility {
    /// Only its own file or type.
    Private,
    /// The package, such as `pub(crate)`, `internal` or a small first letter in Go.
    Package,
    /// Everybody.
    Public,
}
