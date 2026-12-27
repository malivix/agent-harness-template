//! The row `comment-noise`: a comment that says what the next line says. Phrases that tell the history
//! of the code (`moved to`, `refactored`) were tried, and each find was a sentence about the program.

use std::collections::BTreeSet;

use super::super::word_list::{WordList, words_of};
use super::code::Code;
use super::remark::Remark;
use super::{Mark, NOISE};
use crate::engine::answer::Reason;
use crate::engine::facts::{SourceLanguage, TokenKind};

const SMALL: &str = include_str!("small_words.txt");

/// A comment with more words says more than its line.
const MOST: usize = 8;

/// The words of a comment that begin like this many letters of a word of the code are the same.
const STEM: usize = 4;

/// What a sign says in words.
const SIGNS: &[(&str, &[&str])] = &[
    ("+=", &["increment", "increase", "add"]),
    ("++", &["increment", "increase"]),
    ("-=", &["decrement", "decrease", "subtract"]),
    ("--", &["decrement", "decrease"]),
    ("=", &["set", "assign"]),
    (":=", &["set", "assign"]),
];

/// True when the line from `token` on declares what is called `name`: `func Load() {`, or a field.
fn is_go_doc(code: &Code<'_>, token: u32, name: &str) -> bool {
    if code.file.language != SourceLanguage::Go {
        return false;
    }
    let is_item = ["func", "type", "var", "const", "package"].contains(&code.text(token));
    if !is_item {
        // `Name string` in a list of fields, but not the call `name(...)`.
        return code.text(token) == name && !matches!(code.text(token + 1), "(" | ".");
    }
    let line = code.line(token);
    let mut own = (token..code.len()).take_while(|&at| code.line(at) == line);
    own.any(|at| code.text(at) == name)
}

pub(super) fn find(
    code: &Code<'_>,
    remarks: &[Remark<'_>],
    marks: &mut Vec<Mark>,
) -> Result<(), Reason> {
    let small = WordList::read(SMALL)?;
    let mut token = 0;
    let mut before: Option<u32> = None;
    for remark in remarks {
        // The last line of a longer comment is a part of a sentence.
        let is_last = before
            .replace(remark.line)
            .is_some_and(|line| line + 1 == remark.line);
        if !remark.is_alone || remark.is_doc || is_last || !remark.says(2) {
            continue;
        }
        while code.kind(token) != TokenKind::End && code.line(token) <= remark.line {
            token += 1;
        }
        // A comment above a text in a list is the title of a group.
        let is_title = code.kind(token) == TokenKind::Text;
        // In Go the comment of an item starts with its name.
        let first = remark.text.split_whitespace().next().unwrap_or_default();
        let is_doc = is_title || is_go_doc(code, token, first);
        let mut own: BTreeSet<String> = BTreeSet::new();
        while code.kind(token) != TokenKind::End && code.line(token) == remark.line + 1 {
            own.extend(words_of(code.text(token)));
            let sign = SIGNS.iter().find(|(sign, _)| *sign == code.text(token));
            own.extend(
                sign.iter()
                    .flat_map(|(_, words)| *words)
                    .map(|&word| word.to_owned()),
            );
            token += 1;
        }
        let words: Vec<String> = words_of(remark.text)
            .filter(|word| !small.has(word))
            .collect();
        let is_said = |word: &&String| {
            let stem = word.get(..STEM).unwrap_or(word);
            own.range(stem.to_owned()..)
                .next()
                .is_some_and(|next| next.starts_with(stem))
        };
        let said = words.iter().filter(is_said).count();
        if !is_doc && (2..=MOST).contains(&words.len()) && said == words.len() {
            let text = format!("the comment says what its line says: `{}`", remark.text);
            marks.push(Mark::new(NOISE, remark.line, &text));
        }
    }
    Ok(())
}
