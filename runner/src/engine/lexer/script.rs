//! The lexer for TypeScript and JavaScript.

use super::super::Fuel;
use super::super::answer::Reason;
use super::super::facts::{SourceLanguage, Tokens};

/// See [`tokens`](super::tokens). `language` tells `TypeScript` from `Script`: only the second
/// one has markup.
pub(super) fn tokens(
    _language: SourceLanguage,
    _text: &[u8],
    _fuel: &mut Fuel,
    _into: &mut Tokens,
) -> Result<(), Reason> {
    Err(Reason::NotBuilt)
}
