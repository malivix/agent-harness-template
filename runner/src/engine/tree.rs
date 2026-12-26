//! From tokens to the tree: one reader for each language, and the [`TreeReader`] that all of
//! them use. [`NodeKind`](super::facts::NodeKind) says which shapes they write.

mod checkpoint;
mod go;
mod python;
mod reader;
mod rust;
mod script;

pub use checkpoint::Checkpoint;
pub use reader::TreeReader;

use super::Fuel;
use super::answer::Reason;
use super::facts::{SourceLanguage, Tokens, Tree};

/// Writes the tree of `tokens` into `into`, which is emptied first.
///
/// A form that the reader does not know is a gap in `into`, and it goes on after it. An error is
/// about the whole file, and then `into` holds nothing of use.
///
/// # Errors
///
/// [`Reason::TooDeep`], [`Reason::OutOfFuel`] or [`Reason::NotBuilt`].
pub fn tree(
    language: SourceLanguage,
    text: &[u8],
    tokens: &Tokens,
    fuel: &mut Fuel,
    into: &mut Tree,
) -> Result<(), Reason> {
    let reader = TreeReader::new(text, tokens, fuel, into);
    match language {
        SourceLanguage::Rust => rust::tree(reader),
        SourceLanguage::Python => python::tree(reader),
        SourceLanguage::TypeScript | SourceLanguage::Script => script::tree(reader),
        SourceLanguage::Go => go::tree(reader),
    }
}

#[cfg(test)]
mod tests;
