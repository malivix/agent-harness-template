//! The `LineBreaks` type.

/// What a line break does inside a text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineBreaks {
    /// It ends the text, which then has no end of its own.
    Stop,
    /// It belongs to the text.
    Pass,
}
