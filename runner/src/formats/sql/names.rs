//! The `Names` and `Steps` types.

use std::collections::HashSet;

use super::lexer::{Form, Token};
use crate::engine::answer::Reason;

/// The tables and columns of a statement.
#[derive(Debug, Default)]
pub(super) struct Names {
    pub(super) tables: Unique,
    pub(super) columns: Unique,
}

/// Names in the order of the text, each once.
#[derive(Debug, Default)]
pub(super) struct Unique {
    list: Vec<String>,
    seen: HashSet<String>,
}

impl Unique {
    pub(super) fn add(&mut self, name: String) {
        if self.seen.insert(name.clone()) {
            self.list.push(name);
        }
    }

    pub(super) fn into_list(self) -> Vec<String> {
        self.list
    }
}

/// A place in the tokens of a statement.
#[derive(Clone, Debug)]
pub(super) struct Steps<'t, 'a> {
    tokens: &'t [Token<'a>],
    at: usize,
}

impl<'t, 'a> Steps<'t, 'a> {
    pub(super) fn new(tokens: &'t [Token<'a>]) -> Self {
        Self { tokens, at: 0 }
    }

    pub(super) fn peek(&self) -> Option<&'t Token<'a>> {
        self.peek_at(0)
    }

    pub(super) fn peek_at(&self, ahead: usize) -> Option<&'t Token<'a>> {
        self.tokens.get(self.at + ahead)
    }

    pub(super) fn bump(&mut self) {
        self.at += 1;
    }

    /// The tokens that are left.
    pub(super) fn rest(&self) -> &'t [Token<'a>] {
        self.tokens.get(self.at..).unwrap_or_default()
    }

    /// True when the word `ahead` is this one.
    pub(super) fn is_at(&self, ahead: usize, word: &str) -> bool {
        self.peek_at(ahead).is_some_and(|token| token.is(word))
    }

    /// True when the sign `ahead` is this one.
    pub(super) fn is_sign(&self, ahead: usize, sign: &str) -> bool {
        self.peek_at(ahead)
            .is_some_and(|token| token.form == Form::Sign && token.text == sign)
    }

    /// Moves over these words when all of them are next.
    pub(super) fn eat(&mut self, words: &[&str]) -> bool {
        let mut pairs = words.iter().enumerate();
        let are_next = pairs.all(|(ahead, word)| self.is_at(ahead, word));
        if are_next {
            self.at += words.len();
        }
        are_next
    }

    /// Moves over one of these words.
    pub(super) fn eat_any(&mut self, words: &[&str]) -> bool {
        words.iter().any(|word| self.eat(&[word]))
    }

    pub(super) fn eat_sign(&mut self, sign: &str) -> bool {
        let is_next = self.is_sign(0, sign);
        self.at += usize::from(is_next);
        is_next
    }

    /// A name in small letters and without its quotes.
    pub(super) fn name(&mut self) -> Result<String, Reason> {
        let token = self.peek().filter(|token| token.is_name());
        let token = token.ok_or(Reason::UnknownForm)?;
        self.bump();
        if token.form == Form::Word {
            return Ok(token.text.to_lowercase());
        }
        let quote = &token.text[..1];
        let inside = token.text.strip_prefix(quote);
        let inside = inside.and_then(|text| text.strip_suffix(quote));
        let name = inside.unwrap_or(token.text);
        Ok(name.replace(&quote.repeat(2), quote).to_lowercase())
    }

    /// A name with dots.
    pub(super) fn path(&mut self) -> Result<String, Reason> {
        let mut path = self.name()?;
        while self.eat_sign(".") {
            path.push('.');
            path.push_str(&self.name()?);
        }
        Ok(path)
    }

    /// The tokens inside of the brackets that are next, or `None` when there are none.
    pub(super) fn group(&mut self) -> Result<Option<&'t [Token<'a>]>, Reason> {
        if !self.is_sign(0, "(") {
            return Ok(None);
        }
        let start = self.at + 1;
        let mut depth = 0_u32;
        while let Some(token) = self.peek() {
            self.bump();
            match token.text {
                "(" => depth += 1,
                ")" => depth -= 1,
                _ => {}
            }
            if depth == 0 {
                return Ok(self.tokens.get(start..self.at - 1));
            }
        }
        Err(Reason::UnknownForm)
    }
}

/// The parts between the commas that stand in no brackets.
pub(super) fn parts<'t, 'a>(tokens: &'t [Token<'a>]) -> impl Iterator<Item = &'t [Token<'a>]> {
    let mut depth = 0_i32;
    tokens.split(move |token| {
        match token.text {
            "(" | "[" => depth += 1,
            ")" | "]" => depth -= 1,
            _ => {}
        }
        depth == 0 && token.text == ","
    })
}
