//! The `KeptFunction` type.

use super::{NameId, Node, RowRef, SourceLanguage, Tokens};

/// A function that was copied in the first pass, because flow needs its nodes: every function of
/// a changed file, on all sides, and the sample.
#[derive(Clone, Debug)]
pub struct KeptFunction {
    /// Its row in `FileRecord::functions`.
    pub row: RowRef,
    /// Its language.
    pub language: SourceLanguage,
    /// It belongs to the sample that gives the percentiles.
    pub in_sample: bool,
    /// The names of its parameters. They are defined before its first statement.
    pub parameters: Box<[NameId]>,
    /// Local tokens that form a whole call argument on their own.
    pub(crate) single_arguments: Box<[u32]>,
    /// The line of its first byte.
    pub first_line: u32,
    /// Its text, from its first word to its last token.
    pub text: Box<[u8]>,
    /// Its tokens. Places are bytes of `text`, partners are tokens of this list, and the value of
    /// a name is a [`NameId`], also in `Tokens::text_names`. `Tokens::names` is empty.
    pub tokens: Tokens,
    /// Its nodes. The first one is the function itself, and tokens are those of this list.
    pub nodes: Box<[Node]>,
}
