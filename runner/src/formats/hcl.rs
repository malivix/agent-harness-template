//! Reads Terraform.
//!
//! - A value stands as written, with single spaces and without comments. A text without code and
//!   without `\` in it stands without its quotes.
//! - A block inside of another one has an entry of its own with an empty value, and its entries
//!   follow. So two `ingress` blocks can be told apart.
//! - Its labels belong to its name: `provisioner.local-exec.command`.
//! - Entries outside of all blocks are in a block without a kind.

use std::sync::Arc;

use super::yaml::Cursor;
use super::{FormatFile, Formats, HclBlock, SettingEntry, SettingText};
use crate::engine::answer::{LineRange, Reason};
use crate::engine::{Limits, Work};

/// Adds the rows of `file` to `Formats::blocks`, or nothing with the reason. It never guesses: a form
/// that it does not know is [`Reason::UnknownForm`].
pub(super) fn read(file: &FormatFile<'_>, work: &Work, into: &mut Formats) -> Result<(), Reason> {
    let mut reader = Reader {
        cursor: Cursor::new(file.text),
        work,
    };
    let row = |kind: &str, labels, entries, lines| HclBlock {
        path: Arc::clone(file.path),
        kind: kind.to_owned(),
        labels,
        entries,
        lines,
    };
    let mut blocks = Vec::new();
    let mut outside = Vec::new();
    while let Some(part) = reader.part()? {
        match part {
            Part::Entry(entry) => outside.push(entry),
            Part::Block { kind, labels, line } => {
                let mut entries = Vec::new();
                reader.body("", 1, &mut entries)?;
                let last = reader.cursor.line();
                let lines = LineRange { first: line, last };
                blocks.push(row(kind, labels, entries, lines));
            }
        }
    }
    if !reader.cursor.is_end() {
        return Err(Reason::UnknownForm);
    }
    if let (Some(first), Some(last)) = (outside.first(), outside.last()) {
        let (first, last) = (first.line, last.line);
        let lines = LineRange { first, last };
        blocks.push(row("", Vec::new(), outside, lines));
    }
    into.blocks.append(&mut blocks);
    Ok(())
}

/// What can stand in a body.
#[derive(Debug)]
enum Part<'a> {
    Entry(SettingEntry),
    /// A block up to its `{`.
    Block {
        kind: &'a str,
        labels: Vec<String>,
        line: u32,
    },
}

#[derive(Debug)]
struct Reader<'a> {
    cursor: Cursor<'a>,
    work: &'a Work,
}

/// What opens code inside of a text.
const OPENERS: &[&str] = &["${", "%{"];

/// Spaces where the end of a line counts.
const LINE_SPACE: &[u8] = b" \t\r";
/// Spaces where it does not.
const ALL_SPACE: &[u8] = b" \t\r\n";

impl<'a> Reader<'a> {
    /// Reads the body of a block with its `}`. `before` stands before each name.
    fn body(
        &mut self,
        before: &str,
        depth: u32,
        entries: &mut Vec<SettingEntry>,
    ) -> Result<(), Reason> {
        if depth > Limits::DEPTH {
            return Err(Reason::TooDeep);
        }
        while let Some(part) = self.part()? {
            // Names grow with the depth.
            self.work.draw(before.len() as u64)?;
            match part {
                Part::Entry(mut entry) => {
                    entry.name = format!("{before}{}", entry.name);
                    entries.push(entry);
                }
                Part::Block { kind, labels, line } => {
                    let mut name = format!("{before}{kind}");
                    for label in &labels {
                        name.push('.');
                        name.push_str(label);
                    }
                    entries.push(SettingEntry {
                        name: name.clone(),
                        value: SettingText::new(""),
                        line,
                    });
                    name.push('.');
                    self.body(&name, depth + 1, entries)?;
                }
            }
        }
        self.cursor
            .eat("}")
            .then_some(())
            .ok_or(Reason::UnknownForm)
    }

    /// The next entry or the head of the next block. `None` before a `}` and at the end.
    fn part(&mut self) -> Result<Option<Part<'a>>, Reason> {
        self.skip(ALL_SPACE)?;
        if self.cursor.is_end() || self.cursor.peek() == b'}' {
            return Ok(None);
        }
        let line = self.cursor.line();
        let kind = self.name()?;
        self.skip(LINE_SPACE)?;
        if self.cursor.peek() == b'=' {
            self.cursor.bump(1);
            return Ok(Some(Part::Entry(SettingEntry {
                name: kind.to_owned(),
                value: SettingText::new(self.value()?),
                line,
            })));
        }
        let mut labels = Vec::new();
        while !self.cursor.eat("{") {
            if self.cursor.peek() == b'"' {
                let start = self.cursor.place() + 1;
                self.cursor.pass_text(&[])?;
                let label = self.cursor.since(start);
                labels.push(label.strip_suffix('"').unwrap_or(label).to_owned());
            } else {
                labels.push(self.name()?.to_owned());
            }
            self.skip(LINE_SPACE)?;
        }
        Ok(Some(Part::Block { kind, labels, line }))
    }

    fn name(&mut self) -> Result<&'a str, Reason> {
        let is_part =
            |byte: u8| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-') || byte >= 0x80;
        let name = self.cursor.take(is_part);
        let is_name = !name.is_empty();
        is_name.then_some(name).ok_or(Reason::UnknownForm)
    }

    /// Reads a value. It ends with its line, unless a bracket is open.
    fn value(&mut self) -> Result<String, Reason> {
        let mut value = String::new();
        let mut open = Vec::new();
        loop {
            let place = self.cursor.place();
            let space = if open.is_empty() {
                LINE_SPACE
            } else {
                ALL_SPACE
            };
            self.skip(space)?;
            let has_space = self.cursor.place() > place && !value.is_empty();
            let byte = self.cursor.peek();
            let is_over = self.cursor.is_end() || matches!(byte, b'\n' | b'}');
            if open.is_empty() && is_over {
                break;
            }
            let start = self.cursor.place();
            match byte {
                b'"' => self.cursor.pass_text(OPENERS)?,
                b'<' if self.cursor.starts_with("<<") => self.lines_of_text()?,
                b'(' | b'[' | b'{' => {
                    open.push(byte);
                    self.cursor.bump(1);
                }
                b')' | b']' | b'}' => {
                    let fits = matches!(
                        (open.pop(), byte),
                        (Some(b'('), b')') | (Some(b'['), b']') | (Some(b'{'), b'}')
                    );
                    if !fits {
                        return Err(Reason::UnknownForm);
                    }
                    self.cursor.bump(1);
                }
                _ if self.cursor.is_end() => return Err(Reason::UnknownForm),
                _ if self.name().is_ok() => {}
                byte if byte.is_ascii_punctuation() => self.cursor.bump(1),
                _ => return Err(Reason::UnknownForm),
            }
            if has_space {
                value.push(' ');
            }
            value.push_str(self.cursor.since(start));
        }
        if value.is_empty() {
            return Err(Reason::UnknownForm);
        }
        Ok(bare(&value).map(str::to_owned).unwrap_or(value))
    }

    /// Moves over a text of whole lines: `<<EOF` up to the line `EOF`.
    fn lines_of_text(&mut self) -> Result<(), Reason> {
        self.cursor.bump(2);
        self.cursor.eat("-");
        let end = self.name()?;
        self.cursor.eat("\r");
        while self.cursor.eat("\n") {
            self.cursor.take(|byte| matches!(byte, b' ' | b'\t'));
            let is_last = self.cursor.eat(end) && matches!(self.cursor.peek(), b'\r' | b'\n' | 0);
            if is_last {
                return Ok(());
            }
            self.cursor.take(|byte| byte != b'\n');
        }
        Err(Reason::UnknownForm)
    }

    /// Moves over comments and these spaces.
    fn skip(&mut self, space: &[u8]) -> Result<(), Reason> {
        loop {
            self.cursor.take(|byte| space.contains(&byte));
            if self.cursor.peek() == b'#' || self.cursor.starts_with("//") {
                self.cursor.take(|byte| byte != b'\n');
            } else if self.cursor.eat("/*") {
                self.cursor.pass("*/")?;
            } else {
                return Ok(());
            }
        }
    }
}

/// The text of a value that is only a text in quotes.
fn bare(value: &str) -> Option<&str> {
    let text = value.strip_prefix('"')?.strip_suffix('"')?;
    let has_code = OPENERS.iter().any(|opener| text.contains(opener));
    let is_plain = !has_code && !text.contains(['"', '\\']);
    is_plain.then_some(text)
}

#[cfg(test)]
mod tests;
