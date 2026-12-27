//! Names in texts that can stand for code.

use super::super::facts::{FileText, Operator, SourceLanguage, TokenKind, Tokens};
use super::marks::operator;

/// The most bytes of a text that is looked at. A longer one is prose or data.
const MOST_BYTES: usize = 256;

/// Finds the texts of a file that can hold names.
#[derive(Debug)]
pub(in crate::engine) struct CodeTexts<'a> {
    file: &'a FileText<'a>,
    /// The first and the last token of each attribute of Rust.
    attributes: Vec<(u32, u32)>,
}

impl<'a> CodeTexts<'a> {
    pub(in crate::engine) fn new(file: &'a FileText<'a>) -> Self {
        let tokens = file.tokens;
        let mut attributes = Vec::new();
        if file.language == SourceLanguage::Rust {
            let kinds = (0..).zip(&tokens.kind).zip(&tokens.value);
            for ((token, &kind), &value) in kinds {
                if kind != TokenKind::Operator || value != Operator::Hash.code() {
                    continue;
                }
                let is_inner = operator(tokens, token + 1) == Some(Operator::Not);
                let open = token + 1 + u32::from(is_inner);
                let mate = tokens.mate.get(open as usize);
                if operator(tokens, open) == Some(Operator::BracketOpen)
                    && let Some(&mate) = mate.filter(|&&mate| mate != Tokens::NONE)
                {
                    attributes.push((open, mate));
                }
            }
        }
        Self { file, attributes }
    }

    /// The names in the text at `token`. Prose gives none, but one word looks like a name.
    pub(in crate::engine) fn names(&self, token: u32) -> impl Iterator<Item = &'a str> {
        let text = self.inside(token).filter(|text| self.is_code(text));
        // What serde calls in the module `with = "module"`.
        let is_module = text.is_some() && self.is_with(token);
        let called = ["serialize", "deserialize"].into_iter();
        let words = text.unwrap_or_default().split(|letter| !is_part(letter));
        let is_name = |word: &&str| word.starts_with(|first: char| !first.is_numeric());
        words
            .filter(is_name)
            .chain(called.filter(move |_| is_module))
    }

    /// The text without its quotes.
    fn inside(&self, token: u32) -> Option<&'a str> {
        let tokens = self.file.tokens;
        if tokens.kind.get(token as usize) != Some(&TokenKind::Text) {
            return None;
        }
        match self.file.language {
            SourceLanguage::Python => {}
            SourceLanguage::Rust => {
                let next = self.attributes.partition_point(|own| own.0 < token);
                let around = self.attributes.get(next.checked_sub(1)?)?;
                (token < around.1).then_some(())?;
            }
            SourceLanguage::Go
            | SourceLanguage::TypeScript
            | SourceLanguage::Script
            | SourceLanguage::JavaScript => return None,
        }
        let text = tokens.text(token, self.file.text);
        let text = std::str::from_utf8(text.get(..text.len().min(MOST_BYTES + 1))?).ok()?;
        let text = text.trim_start_matches(['r', 'u', 'R', 'U']);
        let text = text.trim_start_matches('#').trim_end_matches('#');
        ["\"\"\"", "'''", "\"", "'"]
            .into_iter()
            .find_map(|quote| text.strip_prefix(quote)?.strip_suffix(quote))
    }

    /// True for a path or a type. In an attribute all is code that has no other signs.
    fn is_code(&self, text: &str) -> bool {
        if self.file.language == SourceLanguage::Rust {
            return text
                .chars()
                .all(|letter| is_part(letter) || ":<>,()[]&+= ".contains(letter));
        }
        let is_type = text.contains(['[', '|']);
        text.chars().all(|letter| {
            is_part(letter) || ".:".contains(letter) || (is_type && "[]|, '\"".contains(letter))
        })
    }

    /// True for the text in `with = "a::b"`.
    fn is_with(&self, token: u32) -> bool {
        let tokens = self.file.tokens;
        let is_value = token > 1 && operator(tokens, token - 1) == Some(Operator::Equal);
        self.file.language == SourceLanguage::Rust
            && is_value
            && tokens.text(token - 2, self.file.text) == b"with"
    }
}

/// True for a letter of a name.
fn is_part(letter: char) -> bool {
    letter == '_' || letter.is_alphanumeric()
}
