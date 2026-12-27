//! The `TokenKind` type.

/// What a token is. The comment says what `Tokens::value` holds for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum TokenKind {
    /// A name, also a word that is reserved only in some places. Value: its number in
    /// `Tokens::names`.
    Name,
    /// A reserved word. Value: the code of the `Keyword`.
    Keyword,
    /// A number. Value: 0.
    Number,
    /// A text, a character or a regular expression, or a piece of a template between two holes.
    /// Value: 0.
    Text,
    /// An operator, bracket or separator. Value: the code of the `Operator`.
    Operator,
    /// The end of a statement in Python, and the semicolon that Go puts in by itself. It can be
    /// empty. Value: 0.
    LineEnd,
    /// A deeper block starts (Python). Empty. Value: 0.
    Indent,
    /// A block ends (Python). Empty. Value: 0.
    Dedent,
    /// A lifetime or a label of Rust. Value: the number of its name without the quote.
    Lifetime,
    /// The start of a text with code inside, such as an f-string or a template. Value: 0.
    TemplateStart,
    /// The end of such a text. Its `mate` is the start. Value: 0.
    TemplateEnd,
    /// A piece of a markup tag, or the text between tags. Value: 0.
    Markup,
    /// The last token of each file. Empty. Value: 0.
    End,
}
