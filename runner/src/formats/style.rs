//! Reads style sheets in CSS.
//!
//! - The conditions and rules around a rule stand before its selector, as written and with a
//!   space between them. `&` is not replaced.
//! - What stands outside of all rules is in a rule without a selector.
//! - A statement such as `@import "a.css"` is an entry with the name `@import`.
//! - A rule without an entry of its own is left out.
//! - A part that is no rule and no entry is a gap at its lines, as browsers pass over it.

use std::sync::Arc;

use super::yaml::Cursor;
use super::{FormatFile, Formats, SettingEntry, SettingText, StyleRule};
use crate::engine::answer::{Gap, LineRange, Reason};
use crate::engine::{Limits, Work};

/// Adds the rows of `file` to `Formats::styles`, or nothing with the reason. It never guesses: a form
/// that it does not know is [`Reason::UnknownForm`].
pub(super) fn read(file: &FormatFile<'_>, work: &Work, into: &mut Formats) -> Result<(), Reason> {
    if file.path.extension().is_some_and(|ending| ending == "scss") {
        return Err(Reason::NotBuilt);
    }
    let mut reader = Reader {
        cursor: Cursor::new(file.text),
    };
    let row = |selector, line| StyleRule {
        path: Arc::clone(file.path),
        selector,
        entries: Vec::new(),
        line,
    };
    let mut rules = vec![row(String::new(), 1)];
    let mut gaps = Vec::new();
    // The open rules, from the outside in.
    let mut open = vec![0];
    while let Some(&current) = open.last() {
        reader.skip()?;
        if reader.cursor.is_end() {
            break;
        }
        let line = reader.cursor.line();
        let part = reader.part()?;
        let text = part.text.trim_end();
        match part.end {
            b'{' => {
                if open.len() > Limits::DEPTH as usize {
                    return Err(Reason::TooDeep);
                }
                let around = &rules[current].selector;
                // Selectors grow with the depth.
                work.draw((around.len() + text.len()) as u64)?;
                let selector = format!("{around} {text}").trim().to_owned();
                open.push(rules.len());
                rules.push(row(selector, line));
            }
            end => {
                let entry = entry(text, part.colon, line);
                if entry.is_none() && !text.is_empty() {
                    let last = reader.cursor.line();
                    gaps.push(Gap {
                        path: Arc::clone(file.path),
                        lines: Some(LineRange { first: line, last }),
                        reason: Reason::UnknownForm,
                    });
                }
                rules[current].entries.extend(entry);
                if end == b'}' {
                    open.pop();
                }
            }
        }
    }
    // A `}` too many ends the outermost rule, and one too few leaves another one open.
    if open.len() != 1 {
        return Err(Reason::UnknownForm);
    }
    into.gaps.append(&mut gaps);
    let filled = rules.into_iter().filter(|rule| !rule.entries.is_empty());
    into.styles.extend(filled);
    Ok(())
}

/// The name and the value in `text`.
fn entry(text: &str, colon: Option<usize>, line: u32) -> Option<SettingEntry> {
    let (name, value) = if text.starts_with('@') {
        let is_name = |sign: char| sign.is_alphanumeric() || matches!(sign, '@' | '-' | '_');
        let end = text.find(|sign| !is_name(sign)).unwrap_or(text.len());
        text.split_at(end)
    } else {
        let colon = colon?;
        (text.get(..colon)?, text.get(colon + 1..)?)
    };
    let name = name.trim();
    let is_own = name.starts_with("--");
    let is_name = !name.is_empty() && !name.contains(char::is_whitespace);
    is_name.then(|| SettingEntry {
        name: if is_own {
            name.to_owned()
        } else {
            name.to_ascii_lowercase()
        },
        value: SettingText::new(value.trim()),
        line,
    })
}

/// A statement or the head of a rule.
#[derive(Debug)]
struct Part {
    /// It with single spaces and without comments.
    text: String,
    /// The first `:` outside of brackets.
    colon: Option<usize>,
    /// The sign that ended it: `{`, `}`, `;` or 0.
    end: u8,
}

#[derive(Debug)]
struct Reader<'a> {
    cursor: Cursor<'a>,
}

impl Reader<'_> {
    fn part(&mut self) -> Result<Part, Reason> {
        let mut text = String::new();
        let mut colon = None;
        // The signs that close the open brackets.
        let mut open = Vec::new();
        loop {
            let place = self.cursor.place();
            self.skip()?;
            if self.cursor.place() > place && !text.is_empty() {
                text.push(' ');
            }
            let byte = self.cursor.peek();
            // The value of a name with `--` can be anything in brackets.
            let is_value = colon.is_some() && text.starts_with("--");
            let is_end = matches!(byte, b';' | b'}') || (byte == b'{' && !is_value);
            if open.is_empty() && (is_end || self.cursor.is_end()) {
                self.cursor.bump(1);
                return Ok(Part {
                    text,
                    colon,
                    end: byte,
                });
            }
            let start = self.cursor.place();
            match byte {
                b'"' | b'\'' => self.cursor.pass_text(&[])?,
                b'\\' => self.escaped(),
                b'(' => {
                    let is_address = text
                        .get(text.len().saturating_sub(3)..)
                        .is_some_and(|word| word.eq_ignore_ascii_case("url"));
                    self.cursor.bump(1);
                    if is_address && self.address() {
                        text.push_str(self.cursor.since(start));
                        continue;
                    }
                    open.push(b')');
                }
                b'[' | b'{' => {
                    open.push(if byte == b'[' { b']' } else { b'}' });
                    self.cursor.bump(1);
                }
                b')' | b']' | b'}' => {
                    if open.pop() != Some(byte) {
                        return Err(Reason::UnknownForm);
                    }
                    self.cursor.bump(1);
                }
                _ if self.cursor.is_end() => return Err(Reason::UnknownForm),
                _ => {
                    if byte == b':' && open.is_empty() {
                        colon = colon.or(Some(text.len()));
                    }
                    self.cursor.bump(1);
                    self.cursor.take(is_plain);
                }
            }
            text.push_str(self.cursor.since(start));
        }
    }

    /// Moves over an address without quotes and its `)`. False when it is a value like others.
    fn address(&mut self) -> bool {
        self.cursor.take(|byte| byte.is_ascii_whitespace());
        if matches!(self.cursor.peek(), b'"' | b'\'' | b'#') {
            return false;
        }
        loop {
            self.cursor
                .take(|byte| !matches!(byte, b'(' | b')' | b'\\'));
            match self.cursor.peek() {
                b'\\' => self.escaped(),
                b'(' => self.cursor.bump(1),
                _ => {
                    self.cursor.bump(1);
                    return true;
                }
            }
        }
    }

    /// Moves over `\` and the sign after it, which can have more than one byte.
    fn escaped(&mut self) {
        self.cursor.bump(2);
        self.cursor.take(|byte| (0x80..0xc0).contains(&byte));
    }

    /// Moves over spaces and comments.
    fn skip(&mut self) -> Result<(), Reason> {
        loop {
            self.cursor.take(|byte| byte.is_ascii_whitespace());
            if self.cursor.eat("/*") {
                self.cursor.pass("*/")?;
            } else {
                return Ok(());
            }
        }
    }
}

/// True for a byte that means nothing by itself.
fn is_plain(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b',' | b'%') || byte >= 0x80
}

#[cfg(test)]
mod tests;
