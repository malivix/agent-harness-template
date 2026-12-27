//! The `FileText` type.

use super::{FileId, SourceFile, SourceLanguage, Tokens, Tree};

/// A file while it is read. It lives only inside of the first pass.
#[derive(Clone, Copy, Debug)]
pub struct FileText<'a> {
    /// Its number.
    pub id: FileId,
    /// Its path, class and sides.
    pub file: &'a SourceFile,
    /// Its language.
    pub language: SourceLanguage,
    /// Its bytes.
    pub text: &'a [u8],
    /// Its tokens.
    pub tokens: &'a Tokens,
    /// Its tree.
    pub tree: &'a Tree,
}
