//! Maps in braces and lists in brackets.

use super::scalar::Side;
use super::{Form, KEY_BYTES, Reader, Slot, is_break};
use crate::engine::answer::Reason;

impl Reader<'_> {
    /// Reads an alias, a list, a map or a text, without its properties.
    pub(super) fn flow_node(&mut self, slot: Slot) -> Result<(), Reason> {
        match self.cursor.peek() {
            b'*' => self.alias(slot),
            b'[' => self.flow_list(slot),
            b'{' => self.flow_map(slot),
            _ => {
                let form = self.scalar_form();
                let text = self.flow_text()?;
                self.scalar(slot, text, form)
            }
        }
    }

    fn flow_map(&mut self, slot: Slot) -> Result<(), Reason> {
        let map = self.enter(slot, Form::Map)?;
        self.cursor.bump(1);
        while !self.closes(b'}')? {
            let (start, line) = (self.cursor.place(), self.cursor.line());
            self.properties()?.of_key()?;
            self.flow_skip()?;
            let key = self.flow_text()?;
            self.flow_skip()?;
            self.flow_pair(map, key, start, line)?;
            self.flow_end(b'}')?;
        }
        self.depth -= 1;
        Ok(())
    }

    fn flow_list(&mut self, slot: Slot) -> Result<(), Reason> {
        let list = self.enter(slot, Form::List)?;
        self.cursor.bump(1);
        while !self.closes(b']')? {
            let (start, line) = (self.cursor.place(), self.cursor.line());
            let item = Slot {
                parent: Some(list),
                key: None,
                line,
            };
            let properties = self.properties()?;
            self.flow_skip()?;
            let is_empty = !properties.is_empty() && matches!(self.cursor.peek(), b',' | b']');
            if is_empty {
                self.anchored(properties, |reader| reader.leaf(item, String::new()))?;
            } else if matches!(self.cursor.peek(), b'*' | b'[' | b'{') {
                self.anchored(properties, |reader| reader.flow_node(item))?;
            } else {
                let form = self.scalar_form();
                let text = self.flow_text()?;
                self.flow_skip()?;
                if self.cursor.peek() == b':' {
                    // `[a: 1]` is a list with a map in it.
                    properties.of_key()?;
                    let map = self.enter(item, Form::Map)?;
                    self.flow_pair(map, text, start, line)?;
                    self.depth -= 1;
                } else {
                    self.anchored(properties, |reader| reader.scalar(item, text, form))?;
                }
            }
            self.flow_end(b']')?;
        }
        self.depth -= 1;
        Ok(())
    }

    /// Reads the value after `key`, which began at `start` in `line`. It can be missing.
    fn flow_pair(&mut self, map: u32, key: String, start: usize, line: u32) -> Result<(), Reason> {
        let slot = Slot {
            parent: Some(map),
            key: Some(key),
            line,
        };
        if self.cursor.peek() != b':' {
            return self.leaf(slot, String::new());
        }
        if self.cursor.line() != line || self.cursor.place() - start > KEY_BYTES {
            return Err(Reason::UnknownForm);
        }
        self.cursor.bump(1);
        self.flow_skip()?;
        let properties = self.properties()?;
        self.flow_skip()?;
        self.anchored(properties, |reader| match reader.cursor.peek() {
            b',' | b'}' | b']' => reader.leaf(slot, String::new()),
            _ => reader.flow_node(slot),
        })
    }

    fn flow_text(&mut self) -> Result<String, Reason> {
        match self.cursor.peek() {
            b'"' | b'\'' => self.quoted(),
            _ => self.plain(Side::Flow),
        }
    }

    /// Moves over `end` when it is next.
    fn closes(&mut self, end: u8) -> Result<bool, Reason> {
        self.flow_skip()?;
        let is_end = self.cursor.peek() == end;
        self.cursor.bump(usize::from(is_end));
        Ok(is_end)
    }

    /// Moves over the comma after an entry. Only `end` can stand there too.
    fn flow_end(&mut self, end: u8) -> Result<(), Reason> {
        self.flow_skip()?;
        match self.cursor.peek() {
            b',' => self.cursor.bump(1),
            byte if byte == end => {}
            _ => return Err(Reason::UnknownForm),
        }
        Ok(())
    }

    /// Moves over spaces, breaks and comments. Tabs are allowed here, because JSON has them.
    fn flow_skip(&mut self) -> Result<(), Reason> {
        loop {
            self.cursor
                .take(|byte| matches!(byte, b' ' | b'\t') || is_break(byte));
            if self.at_any_marker() {
                return Err(Reason::UnknownForm);
            }
            if self.cursor.peek() != b'#' {
                return Ok(());
            }
            self.cursor.take(|byte| !is_break(byte));
        }
    }
}
