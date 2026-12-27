//! The numbers that the lexer for Go gives to words with a meaning. A test compares both lists.

use std::ops::RangeInclusive;

/// `_`, which takes a value and gives it no name.
pub(super) const BLANK: u32 = 0;
/// `assert` and `require`, the packages of testify.
pub(super) const ASSERTIONS: RangeInclusive<u32> = 1..=2;
/// Their functions that compare a value with an expected one.
pub(super) const COMPARING: RangeInclusive<u32> = 3..=11;
