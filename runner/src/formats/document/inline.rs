//! Reads the text of a paragraph: takes the marks away and collects the links.

use super::super::DocumentLink;
use crate::counted;
use crate::engine::Work;
use crate::engine::answer::Reason;

/// A link is not longer than this. So a text of open brackets is still read in linear time, and
/// each look that finds no link draws work.
const LINK_BYTES: usize = 4_096;
/// Longer rows of backticks are text. So at most this many searches for the end of code fail.
const TICKS: usize = 32;

/// The text on one line. `line` is the line where it starts.
pub(super) fn read(
    text: &str,
    line: u32,
    links: &mut Vec<DocumentLink>,
    work: &Work,
) -> Result<String, Reason> {
    let mut inline = Inline {
        text,
        at: 0,
        line,
        links,
        out: String::with_capacity(text.len()),
        open: Vec::new(),
        no_code: [false; TICKS + 1],
        no_tag: false,
    };
    while let Some(sign) = inline.rest().chars().next() {
        inline.step(sign, work)?;
    }
    let words: Vec<&str> = inline.out.split_whitespace().collect();
    Ok(words.join(" "))
}

struct Inline<'a> {
    text: &'a str,
    at: usize,
    line: u32,
    links: &'a mut Vec<DocumentLink>,
    out: String,
    /// The lines of the open `[`.
    open: Vec<u32>,
    /// No code with this many backticks ends behind this place.
    no_code: [bool; TICKS + 1],
    /// No `>` stands behind this place.
    no_tag: bool,
}

impl<'a> Inline<'a> {
    fn rest(&self) -> &'a str {
        &self.text[self.at..]
    }

    fn step(&mut self, sign: char, work: &Work) -> Result<(), Reason> {
        counted::add(1);
        let rest = self.rest();
        let next = rest[sign.len_utf8()..].chars().next();
        match sign {
            '\\' if next.is_some_and(|next| next.is_ascii_punctuation()) => {
                self.out.extend(next);
                self.at += 2;
            }
            '`' => self.code(),
            '!' if next == Some('[') => self.at += 1,
            '[' => {
                self.open.push(self.line);
                self.at += 1;
            }
            ']' => {
                self.at += 1;
                if let Some(line) = self.open.pop() {
                    self.target(line, work)?;
                }
            }
            '<' => self.tag(next),
            '*' | '_' | '~' => self.mark(sign, next),
            _ => {
                if sign == '\n' {
                    self.line = self.line.saturating_add(1);
                }
                self.out.push(sign);
                self.at += sign.len_utf8();
            }
        }
        Ok(())
    }

    /// Moves over `bytes` and counts their lines.
    fn skip(&mut self, bytes: usize) {
        let breaks = self.rest()[..bytes].matches('\n').count();
        let breaks = u32::try_from(breaks).unwrap_or(u32::MAX);
        self.line = self.line.saturating_add(breaks);
        self.at += bytes;
    }

    /// Code keeps its backticks. In it no sign is a mark.
    fn code(&mut self) {
        let rest = self.rest();
        let ticks = rest.len() - rest.trim_start_matches('`').len();
        let end = if ticks > TICKS || self.no_code[ticks] {
            None
        } else {
            let end = code_end(&rest[ticks..], ticks).map(|end| ticks + end);
            self.no_code[ticks] = end.is_none();
            end
        };
        let end = end.unwrap_or(ticks);
        self.out.push_str(&rest[..end]);
        self.skip(end);
    }

    /// The target after `[text]`: `(target "title")`, or `[name]` of a definition.
    fn target(&mut self, line: u32, work: &Work) -> Result<(), Reason> {
        let rest = self.rest();
        let near = rest.floor_char_boundary(LINK_BYTES);
        let near = &rest[..near];
        counted::add(1);
        if near.starts_with('[') {
            let end = near
                .find([']', '\n'])
                .filter(|&end| near[end..].starts_with(']'));
            self.at += end.map_or(0, |end| end + 1);
        } else if let Some((target, end)) = target(near) {
            self.links.push(DocumentLink {
                target: target.to_owned(),
                line,
            });
            self.skip(end);
        } else if near.starts_with('(') {
            work.draw(near.len() as u64)?;
        }
        Ok(())
    }

    /// `<https://example.com>` is a link, and `<b>` is a mark.
    fn tag(&mut self, next: Option<char>) {
        let is_tag = next.is_some_and(|next| next.is_ascii_alphabetic() || "/!".contains(next));
        let end = if is_tag && !self.no_tag {
            let end = self.rest().find('>');
            counted::add(end.unwrap_or(self.rest().len()) as u64);
            self.no_tag = end.is_none();
            end
        } else {
            None
        };
        let Some(end) = end else {
            self.out.push('<');
            self.at += 1;
            return;
        };
        let inner = &self.rest()[1..end];
        let has_scheme = inner.split_once(':').is_some_and(|(scheme, _)| {
            scheme.len() > 1 && scheme.chars().all(|sign| sign.is_ascii_alphanumeric())
        });
        if has_scheme && !inner.contains(char::is_whitespace) {
            self.links.push(DocumentLink {
                target: inner.to_owned(),
                line: self.line,
            });
        }
        self.skip(end + 1);
    }

    /// `*` and `_` are marks beside a word: not between spaces, and `_` not inside a name.
    fn mark(&mut self, sign: char, next: Option<char>) {
        let last = self.text[..self.at].chars().next_back();
        let is_space = |other: Option<char>| other.is_none_or(char::is_whitespace);
        let is_word = |other: Option<char>| other.is_some_and(char::is_alphanumeric);
        let is_text = match sign {
            '_' => is_word(last) && is_word(next),
            '~' => next != Some('~') && last != Some('~'),
            _ => false,
        };
        if is_text || (is_space(last) && is_space(next)) {
            self.out.push(sign);
        }
        self.at += 1;
    }
}

/// Where code ends, with its last backticks: at the next row of exactly `ticks`.
fn code_end(text: &str, ticks: usize) -> Option<usize> {
    let mut at = 0;
    while let Some(start) = text[at..].find('`') {
        counted::add(1 + start as u64);
        let start = at + start;
        let rest = &text[start..];
        let length = rest.len() - rest.trim_start_matches('`').len();
        at = start + length;
        if length == ticks {
            return Some(at);
        }
    }
    None
}

/// The target in `(target "title")`, and where it ends.
fn target(text: &str) -> Option<(&str, usize)> {
    let inner = text.strip_prefix('(')?;
    let own = inner.trim_start();
    let start = text.len() - own.len();
    let (target, end) = if let Some(own) = own.strip_prefix('<') {
        let end = own.find(['>', '\n'])?;
        (&own[..end], start + end + 2)
    } else {
        let mut depth = 0_u32;
        let end = own.find(|sign: char| {
            match sign {
                '(' => depth += 1,
                ')' if depth == 0 => return true,
                ')' => depth -= 1,
                _ => {}
            }
            sign.is_whitespace()
        })?;
        (&own[..end], start + end)
    };
    let rest = text.get(end..)?;
    let title = rest.trim_start();
    let at = end + rest.len() - title.len();
    if title.starts_with(')') {
        return Some((target, at + 1));
    }
    let quote = title.chars().next().filter(|sign| "\"'(".contains(*sign))?;
    let quote = if quote == '(' { ')' } else { quote };
    let close = title[1..].find(quote)? + 2;
    let after = title[close..].trim_start();
    after
        .starts_with(')')
        .then(|| (target, text.len() - after.len() + 1))
}
