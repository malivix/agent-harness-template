//! From text to tokens: one lexer for each language, and the [`Scanner`] that all of them use.

mod go;
mod line_breaks;
mod python;
pub(super) mod rust;
mod scanner;
pub(super) mod script;

pub use line_breaks::LineBreaks;
pub use scanner::Scanner;

use super::Fuel;
use super::answer::Reason;
use super::facts::{SourceLanguage, Tokens};

/// Writes the tokens of `text` into `into`, which is emptied first.
///
/// A form that the lexer does not know is a gap in `into`, and it goes on after it. An error is
/// about the whole file, and then `into` holds nothing of use.
///
/// # Errors
///
/// [`Reason::TooLarge`], [`Reason::OutOfFuel`], [`Reason::NotText`] for bytes that the language
/// does not allow, or [`Reason::NotBuilt`].
pub fn tokens(
    language: SourceLanguage,
    text: &[u8],
    fuel: &mut Fuel,
    into: &mut Tokens,
) -> Result<(), Reason> {
    match language {
        SourceLanguage::Rust => rust::tokens(text, fuel, into),
        SourceLanguage::Python => python::tokens(text, fuel, into),
        SourceLanguage::TypeScript | SourceLanguage::Script | SourceLanguage::JavaScript => {
            script::tokens(language, text, fuel, into)
        }
        SourceLanguage::Go => go::tokens(text, fuel, into),
    }
}

#[cfg(test)]
mod tests;
