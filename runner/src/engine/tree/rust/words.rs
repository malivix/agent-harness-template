//! The words that mean something in Rust only in some places, by their number in `Tokens::names`.
//! The list is `WORDS` of the lexer.

pub(super) const UNDERSCORE: u32 = 0;
pub(super) const UNION: u32 = 1;
pub(super) const MACRO_RULES: u32 = 2;
pub(super) const MACRO: u32 = 3;
pub(super) const AUTO: u32 = 4;
pub(super) const DEFAULT: u32 = 5;
pub(super) const SAFE: u32 = 6;
pub(super) const RAW: u32 = 7;
pub(super) const TRY: u32 = 8;
pub(super) const GEN: u32 = 9;
pub(super) const YIELD: u32 = 10;
pub(super) const BOX: u32 = 11;
pub(super) const CFG: u32 = 12;
pub(super) const CFG_ALL: u32 = 13;
pub(super) const TEST: u32 = 14;
/// The last word that marks a test as an attribute. [`TEST`] is the first.
pub(super) const LAST_TEST: u32 = 18;
pub(super) const VEC: u32 = 19;
/// The first macro that checks one condition.
pub(super) const ASSERT: u32 = 20;
/// The first macro that compares two values. All up to [`LAST_ASSERT`] do.
pub(super) const ASSERT_EQ: u32 = 22;
pub(super) const LAST_ASSERT: u32 = 25;
pub(super) const PATH: u32 = 26;

#[cfg(test)]
mod tests {
    use super::super::super::super::lexer::rust::WORDS;
    use super::*;

    #[test]
    fn each_number_is_the_place_of_its_word() {
        let numbers = [
            (UNDERSCORE, "_"),
            (UNION, "union"),
            (MACRO_RULES, "macro_rules"),
            (MACRO, "macro"),
            (AUTO, "auto"),
            (DEFAULT, "default"),
            (SAFE, "safe"),
            (RAW, "raw"),
            (TRY, "try"),
            (GEN, "gen"),
            (YIELD, "yield"),
            (BOX, "box"),
            (CFG, "cfg"),
            (CFG_ALL, "all"),
            (TEST, "test"),
            (LAST_TEST, "wasm_bindgen_test"),
            (VEC, "vec"),
            (ASSERT, "assert"),
            (ASSERT_EQ, "assert_eq"),
            (LAST_ASSERT, "debug_assert_ne"),
            (PATH, "path"),
        ];
        for (number, word) in numbers {
            assert_eq!(WORDS[number as usize], word);
        }
        assert_eq!(WORDS.len(), PATH as usize + 1);
    }
}
