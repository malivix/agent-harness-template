//! The `TextName` type.

/// A name that the inside of a text uses: `count` in `println!("{count}")`. Only the macro that gets
/// the text knows whether it reads it so, so such a use is never certain.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextName {
    /// The text.
    pub token: u32,
    /// The number that a token with this name would have as its value.
    pub name: u32,
}
