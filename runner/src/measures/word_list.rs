//! The `WordList` type, and the words of a name.

use std::collections::BTreeSet;

use crate::engine::answer::Reason;

/// How a list starts. The runner is public, so a list whose licence nobody knows is not used.
const LICENCE: &str = "# Licence: ";

/// Words that are built into the runner, one in each line, in small letters.
#[derive(Debug)]
pub(super) struct WordList(BTreeSet<&'static str>);

impl WordList {
    /// Reads the text of a list. A line with `#` is a comment, and the first one names the licence.
    ///
    /// # Errors
    ///
    /// [`Reason::UnknownForm`] without a licence or without a word.
    pub(super) fn read(text: &'static str) -> Result<Self, Reason> {
        let lines = text.lines().map(str::trim);
        let lines = lines.filter(|line| !line.is_empty() && !line.starts_with('#'));
        let words: BTreeSet<&str> = lines.collect();
        let licence = text
            .strip_prefix(LICENCE)
            .and_then(|rest| rest.lines().next());
        if licence.is_none_or(|licence| licence.trim().is_empty()) || words.is_empty() {
            return Err(Reason::UnknownForm);
        }
        Ok(Self(words))
    }

    pub(super) fn has(&self, word: &str) -> bool {
        self.0.contains(word)
    }
}

/// The types of a bare number.
#[rustfmt::skip]
pub(super) const NUMBERS: &[&str] = &[
    "u8", "u16", "u32", "u64", "u128", "usize", "i8", "i16", "i32", "i64", "i128", "isize", "f32",
    "f64", "int", "int8", "int16", "int32", "int64", "uint", "uint8", "uint16", "uint32", "uint64",
    "float", "float32", "float64", "number",
];

/// The words of a name or a text in small letters: `HTTPServer_v2` has `http`, `server`, `v` and
/// `2`.
pub(super) fn words_of(text: &str) -> impl Iterator<Item = String> + '_ {
    let kind = |sign: char| {
        if sign.is_numeric() {
            1
        } else if sign.is_uppercase() {
            2
        } else {
            u8::from(sign.is_alphabetic()) * 3
        }
    };
    let parts = text.split(|sign: char| !sign.is_alphanumeric());
    parts.flat_map(move |part| {
        let signs: Vec<char> = part.chars().collect();
        let mut words = Vec::new();
        let mut word = String::new();
        for (at, &sign) in signs.iter().enumerate() {
            let before = at.checked_sub(1).map_or(0, |at| kind(signs[at]));
            let next = signs.get(at + 1).map_or(0, |&next| kind(next));
            let own = kind(sign);
            // `aB`, and the `S` of `HTTPServer`.
            let is_start =
                own != before && !(before == 2 && own == 3) || before == 2 && own == 2 && next == 3;
            if is_start && !word.is_empty() {
                words.push(std::mem::take(&mut word));
            }
            word.extend(sign.to_lowercase());
        }
        words.push(word);
        words.into_iter().filter(|own| !own.is_empty())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_without_a_licence_is_refused() {
        let refused = |text| WordList::read(text).unwrap_err();
        assert_eq!(refused("fast\n"), Reason::UnknownForm);
        assert_eq!(refused("# Licence: \nfast\n"), Reason::UnknownForm);
        assert_eq!(refused("# Licence: MIT\n# fast\n"), Reason::UnknownForm);
        let list = WordList::read("# Licence: MIT\n\nslow\nfast\n").unwrap();
        assert!(list.has("fast") && !list.has("# licence: mit"));
    }

    #[test]
    fn a_name_gives_its_words() {
        let words = |text| words_of(text).collect::<Vec<_>>().join(" ");
        assert_eq!(words("HTTPServer_v2"), "http server v 2");
        assert_eq!(words("loadUserByID(x)"), "load user by id x");
        assert_eq!(words("Größe-ÄNDERN"), "größe ändern");
        assert_eq!(words("--"), "");
    }
}
