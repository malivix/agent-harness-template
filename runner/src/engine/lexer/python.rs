//! The lexer for Python.

use super::super::Fuel;
use super::super::answer::Reason;
use super::super::facts::Tokens;

/// See [`tokens`](super::tokens).
pub(super) fn tokens(_text: &[u8], _fuel: &mut Fuel, _into: &mut Tokens) -> Result<(), Reason> {
    Err(Reason::NotBuilt)
}
