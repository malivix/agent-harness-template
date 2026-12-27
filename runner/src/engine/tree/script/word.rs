//! The `Word` type.

use super::super::super::facts::TokenKind;
use super::super::super::lexer::script::WORDS;

/// A word that the language reserves only in some places. Its number is the one that the lexer
/// gives to the name: its place in `WORDS` of the lexer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub(super) enum Word {
    Abstract,
    Accessor,
    As,
    Asserts,
    Async,
    Constructor,
    Declare,
    Exports,
    From,
    Get,
    Global,
    Implements,
    Infer,
    Interface,
    Is,
    Keyof,
    Module,
    Namespace,
    Of,
    Out,
    Override,
    Private,
    Protected,
    Public,
    Readonly,
    Require,
    Satisfies,
    Set,
    Static,
    Type,
    Unique,
    Using,
}

/// Every word, by its number.
pub(super) const ALL: [Word; WORDS.len()] = [
    Word::Abstract,
    Word::Accessor,
    Word::As,
    Word::Asserts,
    Word::Async,
    Word::Constructor,
    Word::Declare,
    Word::Exports,
    Word::From,
    Word::Get,
    Word::Global,
    Word::Implements,
    Word::Infer,
    Word::Interface,
    Word::Is,
    Word::Keyof,
    Word::Module,
    Word::Namespace,
    Word::Of,
    Word::Out,
    Word::Override,
    Word::Private,
    Word::Protected,
    Word::Public,
    Word::Readonly,
    Word::Require,
    Word::Satisfies,
    Word::Set,
    Word::Static,
    Word::Type,
    Word::Unique,
    Word::Using,
];

impl Word {
    /// The word of a token, given as kind and value.
    pub(super) fn of((kind, value): (TokenKind, u32)) -> Option<Self> {
        if kind != TokenKind::Name {
            return None;
        }
        ALL.get(value as usize).copied()
    }
}
