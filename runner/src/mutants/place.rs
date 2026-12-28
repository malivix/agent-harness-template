//! The `Place` type: where a mutant can stand, before anybody has tried it.

use std::ops::Range;

use super::MutantKind;

/// A change that can be made at one place of a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Place {
    pub(super) kind: MutantKind,
    /// The line, from 1.
    pub(super) line: u32,
    /// The function around it.
    pub(super) function: String,
    /// The code as it is, in one line.
    pub(super) was: String,
    /// What stands there instead, in one line.
    pub(super) now: String,
    /// What a test must do to notice it.
    pub(super) advice: String,
    /// What is written, or why nothing can be.
    pub(super) edit: Result<Edit, &'static str>,
}

/// How the text of a file changes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Edit {
    /// The bytes that it is about. They stay in the file, for the time when the mutant is off.
    pub(super) whole: Range<usize>,
    /// What happens when it is on.
    pub(super) shape: Shape,
}

/// What a mutant does when it is on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Shape {
    /// The function returns this value at once. The text is empty for none. `whole` is empty and
    /// stands at the start of the body.
    Return(String),
    /// The expression is this one.
    Instead(String),
    /// The condition has the other value.
    Turned,
    /// The statement is left out.
    LeftOut,
}
