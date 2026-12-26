//! Reads JSON into nodes, also with comments and with a comma after the last item, as
//! `tsconfig.json` has them. `serde_json` knows neither those nor lines.

use std::borrow::Cow;

use serde_json::Number;

use super::node::{Node, Value};
use crate::engine::Limits;
use crate::engine::answer::Reason;

/// Reads a whole file.
pub(in crate::formats) fn parse(text: &str) -> Result<Node<'_>, Reason> {
    let mut reader = Reader {
        // npm and TypeScript skip a mark at the start too.
        rest: text.strip_prefix('\u{feff}').unwrap_or(text),
        line: 1,
    };
    let node = reader.node(0)?;
    reader.skip()?;
    if reader.rest.is_empty() {
        Ok(node)
    } else {
        Err(Reason::UnknownForm)
    }
}

struct Reader<'a> {
    rest: &'a str,
    line: u32,
}

impl<'a> Reader<'a> {
    /// Moves over `bytes`, which end at a border of a character, and gives them.
    fn take(&mut self, bytes: usize) -> &'a str {
        let (taken, rest) = self.rest.split_at(bytes);
        self.rest = rest;
        taken
    }

    fn take_lines(&mut self, bytes: usize) {
        let breaks = self.take(bytes).bytes().filter(|byte| *byte == b'\n');
        let breaks = u32::try_from(breaks.count()).unwrap_or(u32::MAX);
        self.line = self.line.saturating_add(breaks);
    }

    fn take_sign(&mut self, sign: char) -> bool {
        let rest = self.rest.strip_prefix(sign);
        self.rest = rest.unwrap_or(self.rest);
        rest.is_some()
    }

    /// Moves over spaces and comments.
    fn skip(&mut self) -> Result<(), Reason> {
        loop {
            let is_space = |byte: u8| matches!(byte, b' ' | b'\t' | b'\n' | b'\r');
            let end = self.rest.bytes().position(|byte| !is_space(byte));
            self.take_lines(end.unwrap_or(self.rest.len()));
            if self.rest.starts_with("//") {
                self.take(self.rest.find('\n').unwrap_or(self.rest.len()));
            } else if self.rest.starts_with("/*") {
                let close = self.rest[2..].find("*/").ok_or(Reason::UnknownForm)?;
                self.take_lines(close + 4);
            } else {
                return Ok(());
            }
        }
    }

    fn node(&mut self, depth: u32) -> Result<Node<'a>, Reason> {
        if depth > Limits::DEPTH {
            return Err(Reason::TooDeep);
        }
        self.skip()?;
        let line = self.line;
        let value = if self.take_sign('{') {
            self.table(depth)?
        } else if self.take_sign('[') {
            self.list(depth)?
        } else if self.rest.starts_with('"') {
            Value::Text(self.text()?)
        } else {
            self.plain()?
        };
        Ok(Node { value, line })
    }

    fn table(&mut self, depth: u32) -> Result<Value<'a>, Reason> {
        let mut fields = Vec::new();
        while !self.ends('}')? {
            let line = self.line;
            let key = self.text()?;
            self.skip()?;
            if !self.take_sign(':') {
                return Err(Reason::UnknownForm);
            }
            let node = self.node(depth + 1)?;
            fields.push((key, Node { line, ..node }));
            self.comma('}')?;
        }
        Ok(Value::Table(fields))
    }

    fn list(&mut self, depth: u32) -> Result<Value<'a>, Reason> {
        let mut items = Vec::new();
        while !self.ends(']')? {
            items.push(self.node(depth + 1)?);
            self.comma(']')?;
        }
        Ok(Value::List(items))
    }

    fn ends(&mut self, sign: char) -> Result<bool, Reason> {
        self.skip()?;
        Ok(self.take_sign(sign))
    }

    /// Moves over the comma after an item. Only the last one before `end` can be without.
    fn comma(&mut self, end: char) -> Result<(), Reason> {
        self.skip()?;
        if self.take_sign(',') || self.rest.starts_with(end) {
            Ok(())
        } else {
            Err(Reason::UnknownForm)
        }
    }

    fn text(&mut self) -> Result<Cow<'a, str>, Reason> {
        let inner = self.rest.strip_prefix('"').ok_or(Reason::UnknownForm)?;
        let mut is_escaped = false;
        let mut has_escapes = false;
        let end = inner.bytes().position(|byte| {
            let is_end = byte == b'"' && !is_escaped;
            is_escaped = byte == b'\\' && !is_escaped;
            has_escapes |= is_escaped;
            is_end
        });
        let end = end.ok_or(Reason::UnknownForm)?;
        let whole = self.take(end + 2);
        let text = &whole[1..=end];
        if has_escapes {
            let whole = serde_json::from_str(whole);
            return whole.map(Cow::Owned).map_err(|_error| Reason::UnknownForm);
        }
        if text.bytes().any(|byte| byte < b' ') {
            return Err(Reason::UnknownForm);
        }
        Ok(Cow::Borrowed(text))
    }

    fn plain(&mut self) -> Result<Value<'a>, Reason> {
        let is_part = |byte: u8| byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'-' | b'.');
        let end = self.rest.bytes().position(|byte| !is_part(byte));
        let word = self.take(end.unwrap_or(self.rest.len()));
        let is_known = matches!(word, "true" | "false" | "null");
        if is_known || serde_json::from_str::<Number>(word).is_ok() {
            Ok(Value::Plain(Cow::Borrowed(word)))
        } else {
            Err(Reason::UnknownForm)
        }
    }
}
