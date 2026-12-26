//! The `Value` type.

/// What an expression was, as far as the code around it needs to know.
#[derive(Clone, Copy, Default)]
pub(super) struct Value {
    /// The first token of a run of names with dots that reaches to its end. Brackets around it
    /// may stand in between.
    pub(super) names: Option<u32>,
    /// Something that is no name stands before that run.
    pub(super) is_partial: bool,
    /// The row of the call that it ends with.
    pub(super) call: Option<u32>,
    /// The row of its first literal, when it is nothing else.
    pub(super) literal: Option<u32>,
}

impl Value {
    /// Anything that is not of interest.
    pub(super) const OTHER: Self = Self {
        names: None,
        is_partial: true,
        call: None,
        literal: None,
    };
}
