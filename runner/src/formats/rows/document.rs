//! The `Document` type.

use std::path::Path;
use std::sync::Arc;

use super::{CodeBlock, DocumentLink, Heading, Paragraph};

/// A text for people.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Document {
    /// Its path below the root.
    pub path: Arc<Path>,
    /// Its headings.
    pub headings: Vec<Heading>,
    /// Its links.
    pub links: Vec<DocumentLink>,
    /// Its blocks of code.
    pub code: Vec<CodeBlock>,
    /// Its text without headings and code.
    pub paragraphs: Vec<Paragraph>,
}
