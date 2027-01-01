//! The `Rests` type.

/// What a value rests on. It decides which gaps can alter the value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Rests {
    /// Only on the lines of its place, such as the length of a function. A file that was not
    /// read elsewhere does not touch it.
    OnPlace,
    /// On the whole scope of the row, such as the number of users of a module.
    OnScope,
    /// The whole scope, with a separate review of which links affect
    /// this value at each merge base. Requires a weighed row. An unread
    /// file still weakens the value on its own side.
    CheckedScope,
}
