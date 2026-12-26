//! The `ChangeStatus` type.

/// What happened to a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ChangeStatus {
    /// It is new.
    Added,
    /// Its text changed.
    Modified,
    /// It is gone.
    Deleted,
    /// It has another path, and its text can have changed too.
    Renamed,
    /// It is a copy of another file.
    Copied,
    /// It became a link, or stopped being one.
    TypeChanged,
}
