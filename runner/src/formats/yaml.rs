//! Reads YAML, and JSON as a part of it.
//!
//! It accepts what `PyYAML` accepts, without the rare forms: a key that is no short text or has an
//! own tag, and tabs between the parts. Each of them makes the whole file unknown. A value keeps
//! its own tag, such as `!Ref`, beside its text. An alias stands for a copy of its node. A merge key stays a node with the name
//! `<<`, so who looks for a key has to look there too.

mod cursor;
mod flow;
mod scalar;

pub(super) use cursor::Cursor;

use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

use super::{FormatFile, Formats, SettingText, YamlNode, YamlTree, contract};
use crate::engine::answer::Reason;
use crate::engine::{Fuel, Limits, Work};
use scalar::Side;

/// Adds the rows of `file` to `Formats::yaml`, or nothing with the reason. It never guesses: a form
/// that it does not know is [`Reason::UnknownForm`]. A contract with a name of its own choice is
/// found here, by its first keys.
pub(super) fn read(file: &FormatFile<'_>, work: &Work, into: &mut Formats) -> Result<(), Reason> {
    let tree = tree(file, work)?;
    if contract::is_contract(&tree) {
        contract::add(&tree, work, into)?;
    }
    into.yaml.push(tree);
    Ok(())
}

/// The nodes of `file`.
pub(super) fn tree(file: &FormatFile<'_>, work: &Work) -> Result<YamlTree, Reason> {
    parse(file, work, None).map(|(tree, _)| tree)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Form {
    Plain,
    Text,
    List,
    Map,
}
/// Preserve syntax only for example comparisons. Other rows need no extra storage.
pub(super) fn with_forms(
    file: &FormatFile<'_>,
    work: &Work,
) -> Result<(YamlTree, Vec<Form>), Reason> {
    parse(file, work, Some(Vec::new()))
}
fn parse(
    file: &FormatFile<'_>,
    work: &Work,
    forms: Option<Vec<Form>>,
) -> Result<(YamlTree, Vec<Form>), Reason> {
    let mut after_returns = file.text.split('\r').skip(1);
    let has_lone_return = after_returns.any(|rest| !rest.starts_with('\n'));
    if has_lone_return || file.text.chars().any(is_refused) {
        return Err(Reason::UnknownForm);
    }
    let mut reader = Reader {
        cursor: Cursor::new(file.text),
        nodes: Vec::new(),
        forms,
        anchors: HashMap::new(),
        copies: Fuel::new(COPY_STEPS.saturating_add(4 * file.text.len() as u64)),
        depth: 0,
    };
    reader.stream()?;
    // Many small files with many copies cost as much as large ones.
    work.draw(reader.copies.spent())?;
    Ok((
        YamlTree {
            path: Arc::clone(file.path),
            nodes: reader.nodes,
        },
        reader.forms.unwrap_or_default(),
    ))
}

/// Signs that YAML forbids, or that only YAML 1.1 takes for a line break.
fn is_refused(sign: char) -> bool {
    match sign {
        '\t' | '\n' | '\r' => false,
        '\u{2028}' | '\u{2029}' | '\u{fffe}' | '\u{ffff}' => true,
        _ => sign.is_control(),
    }
}

fn is_break(byte: u8) -> bool {
    matches!(byte, b'\r' | b'\n')
}

/// True for what ends a word: a space, a break or the end.
fn is_blank(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\r' | b'\n' | 0)
}

/// Where a node goes.
#[derive(Debug)]
struct Slot {
    parent: Option<u32>,
    key: Option<String>,
    line: u32,
}

/// What stands around a node in block form.
#[derive(Clone, Copy, Debug)]
struct Around {
    /// The column of the map or list around it, or -1. The node stands further right.
    indent: i64,
    /// A list may stand at `indent` itself, as below a key.
    takes_list: bool,
    /// A map or a list may start in the same line, as after `- `.
    can_nest: bool,
}

/// What stands before a node.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Properties<'a> {
    anchor: Option<&'a str>,
    /// With its `!`.
    tag: Option<&'a str>,
}

impl<'a> Properties<'a> {
    fn is_empty(self) -> bool {
        self == Self::default()
    }

    /// The tag, when it gives the text another meaning. One of a basic type says what the text
    /// shows.
    fn own_tag(self) -> Option<&'a str> {
        const KNOWN: [&str; 7] = [
            "!!bool", "!!float", "!!int", "!!map", "!!null", "!!seq", "!!str",
        ];
        self.tag.filter(|tag| !KNOWN.contains(tag))
    }

    /// The same before a key, which has no place for a tag.
    fn of_key(self) -> Result<(), Reason> {
        let has_tag = self.own_tag().is_some();
        (!has_tag).then_some(()).ok_or(Reason::UnknownForm)
    }
}

#[derive(Debug)]
struct Reader<'a> {
    cursor: Cursor<'a>,
    nodes: Vec<YamlNode>,
    forms: Option<Vec<Form>>,
    /// The nodes below each anchor of this document, with the anchored one.
    anchors: HashMap<&'a str, Range<usize>>,
    /// Copies of a copy grow fast, so all of them together stay in proportion to the file.
    copies: Fuel,
    depth: u32,
}

/// Steps for copies that also a small file gets: 4 for each node and 1 for each byte.
const COPY_STEPS: u64 = 400_000;

/// The longest key, with its quotes. YAML sets it.
const KEY_BYTES: usize = 1024;

impl<'a> Reader<'a> {
    fn stream(&mut self) -> Result<(), Reason> {
        loop {
            self.skip();
            let has_directive = self.cursor.column() == 0 && self.cursor.starts_with("%YAML ");
            if has_directive {
                self.cursor.take(|byte| !is_break(byte));
                self.skip();
            }
            let is_marked = self.at_marker("---");
            if has_directive && !is_marked {
                return Err(Reason::UnknownForm);
            }
            if is_marked {
                self.cursor.bump(3);
            } else if self.at_marker("...") {
                self.cursor.bump(3);
                continue;
            } else if self.cursor.is_end() {
                return Ok(());
            }
            self.anchors.clear();
            let around = Around {
                indent: -1,
                takes_list: false,
                can_nest: !is_marked,
            };
            let slot = Slot {
                parent: None,
                key: None,
                line: self.cursor.line(),
            };
            self.block_node(slot, around)?;
            self.skip();
            let is_over = self.cursor.is_end() || self.at_any_marker();
            if !is_over {
                return Err(Reason::UnknownForm);
            }
        }
    }

    /// Reads one node in block form. Nothing at all is an empty value.
    fn block_node(&mut self, slot: Slot, around: Around) -> Result<(), Reason> {
        let line = self.cursor.line();
        self.skip();
        let mut can_nest = around.can_nest || self.cursor.line() != line;
        if !self.belongs(around, line) {
            return self.leaf(slot, String::new());
        }
        // Properties in a line of their own belong to the node, others to the first key in it.
        let mut start = (self.cursor.place(), self.cursor.column());
        let mut own = self.properties()?;
        let mut outer = Properties::default();
        if !own.is_empty() {
            let properties_line = self.cursor.line();
            self.skip();
            let is_below = self.cursor.line() != properties_line;
            if !self.belongs(around, properties_line) {
                return self.anchored(own, |reader| reader.leaf(slot, String::new()));
            }
            if is_below {
                can_nest = true;
                start = (self.cursor.place(), self.cursor.column());
                outer = own;
                own = self.properties()?;
                self.take_spaces();
            }
        }
        if self.at_item() {
            if !can_nest || !own.is_empty() {
                return Err(Reason::UnknownForm);
            }
            let indent = around.indent;
            return self.anchored(outer, |reader| reader.block_list(slot, start.1, indent));
        }
        let first_line = self.cursor.line();
        let form = self.scalar_form();
        let text = match self.cursor.peek() {
            b'|' | b'>' => {
                let text = self.block_scalar(around.indent)?;
                return self.anchored(one_of(outer, own)?, |reader| {
                    reader.scalar(slot, text, Form::Text)
                });
            }
            b'*' | b'[' | b'{' => {
                let anchor = one_of(outer, own)?;
                return self.anchored(anchor, |reader| reader.flow_node(slot));
            }
            b'"' | b'\'' => self.quoted()?,
            _ => self.plain(Side::Block(around.indent))?,
        };
        self.take_spaces();
        if self.at_value() {
            let is_key = can_nest && self.is_short_key(start.0, first_line);
            if !is_key {
                return Err(Reason::UnknownForm);
            }
            own.of_key()?;
            return self.anchored(outer, |reader| reader.block_map(slot, start.1, text));
        }
        self.anchored(one_of(outer, own)?, |reader| {
            reader.scalar(slot, text, form)
        })
    }

    /// Reads a map from the `:` after its first key.
    fn block_map(&mut self, slot: Slot, column: usize, first: String) -> Result<(), Reason> {
        let around = Around {
            indent: i64::try_from(column).unwrap_or(i64::MAX),
            takes_list: true,
            can_nest: false,
        };
        let mut line = self.cursor.line();
        let map = self.enter(slot, Form::Map)?;
        let mut key = first;
        loop {
            self.cursor.bump(1);
            let entry = Slot {
                parent: Some(map),
                key: Some(key),
                line,
            };
            self.block_node(entry, around)?;
            if !self.goes_on(column)? {
                break;
            }
            line = self.cursor.line();
            key = self.block_key()?;
        }
        self.depth -= 1;
        Ok(())
    }

    /// Reads a key up to its `:`.
    fn block_key(&mut self) -> Result<String, Reason> {
        let (start, line) = (self.cursor.place(), self.cursor.line());
        self.properties()?.of_key()?;
        self.take_spaces();
        let key = match self.cursor.peek() {
            b'"' | b'\'' => self.quoted()?,
            _ => self.plain(Side::Block(-1))?,
        };
        self.take_spaces();
        let is_key = self.at_value() && self.is_short_key(start, line);
        is_key.then_some(key).ok_or(Reason::UnknownForm)
    }

    /// Reads a list from its first `-`. One at the column of the map around it ends at the next key.
    fn block_list(&mut self, slot: Slot, column: usize, outer: i64) -> Result<(), Reason> {
        let around = Around {
            indent: i64::try_from(column).unwrap_or(i64::MAX),
            takes_list: false,
            can_nest: true,
        };
        let list = self.enter(slot, Form::List)?;
        loop {
            let item = Slot {
                parent: Some(list),
                key: None,
                line: self.cursor.line(),
            };
            self.cursor.bump(1);
            self.block_node(item, around)?;
            if !self.goes_on(column)? {
                break;
            }
            if !self.at_item() {
                if around.indent == outer {
                    break;
                }
                return Err(Reason::UnknownForm);
            }
        }
        self.depth -= 1;
        Ok(())
    }

    /// True when the next content belongs to the map or list at `column`.
    fn goes_on(&mut self, column: usize) -> Result<bool, Reason> {
        self.skip();
        let is_over = self.cursor.is_end() || self.at_any_marker();
        if is_over || self.cursor.column() < column {
            return Ok(false);
        }
        let is_level = self.cursor.column() == column;
        is_level.then_some(true).ok_or(Reason::UnknownForm)
    }

    /// True when the next content is the node inside of `around` that began in `line`.
    fn belongs(&self, around: Around, line: u32) -> bool {
        if self.cursor.is_end() {
            return false;
        }
        if self.cursor.line() == line {
            return true;
        }
        let column = i64::try_from(self.cursor.column()).unwrap_or(i64::MAX);
        let is_inside = column > around.indent
            || (column == around.indent && around.takes_list && self.at_item());
        is_inside && !self.at_any_marker()
    }

    fn is_short_key(&self, start: usize, line: u32) -> bool {
        self.cursor.line() == line && self.cursor.place() - start <= KEY_BYTES
    }

    /// Reads a tag and an anchor.
    fn properties(&mut self) -> Result<Properties<'a>, Reason> {
        let mut found = Properties::default();
        loop {
            self.take_spaces();
            match self.cursor.peek() {
                b'&' if found.anchor.is_none() => found.anchor = Some(self.anchor()?),
                b'!' if found.tag.is_none() => found.tag = Some(self.tag()),
                _ => return Ok(found),
            }
        }
    }

    /// The name after `&` or `*`.
    fn anchor(&mut self) -> Result<&'a str, Reason> {
        self.cursor.bump(1);
        let is_part = |byte: u8| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_');
        let name = self.cursor.take(is_part);
        let next = self.cursor.peek();
        let is_whole = is_blank(next) || matches!(next, b',' | b']' | b'}');
        if name.is_empty() || !is_whole {
            return Err(Reason::UnknownForm);
        }
        Ok(name)
    }

    fn tag(&mut self) -> &'a str {
        let is_part = |byte: u8| !is_blank(byte) && !matches!(byte, b',' | b']' | b'}');
        self.cursor.take(is_part)
    }

    /// Adds a node with `add` and remembers it under its anchor.
    fn anchored(
        &mut self,
        properties: Properties<'a>,
        add: impl FnOnce(&mut Self) -> Result<(), Reason>,
    ) -> Result<(), Reason> {
        let start = self.nodes.len();
        add(self)?;
        if let (Some(tag), Some(node)) = (properties.own_tag(), self.nodes.get_mut(start)) {
            node.tag = Some(tag.into());
        }
        if let Some(anchor) = properties.anchor {
            self.anchors.insert(anchor, start..self.nodes.len());
        }
        Ok(())
    }

    /// Copies the nodes of an anchor. An alias inside of its own node finds nothing.
    fn alias(&mut self, slot: Slot) -> Result<(), Reason> {
        let name = self.anchor()?;
        let range = self.anchors.get(name).cloned();
        let range = range.ok_or(Reason::UnknownForm)?;
        let first = range.start;
        let copy = self.next_index()?;
        for index in range {
            let mut node = self.nodes[index].clone();
            let text = node.value.as_ref().map_or(0, |text| text.reveal().len());
            let key = node.key.as_ref().map_or(0, String::len);
            self.copies.draw(4 + (text + key) as u64)?;
            // The nodes of a range stand below its first one, so the distance stays.
            node.parent = node.parent.map(|parent| {
                let distance = (parent as usize).saturating_sub(first);
                copy.saturating_add(u32::try_from(distance).unwrap_or(u32::MAX))
            });
            self.nodes.push(node);
            if let Some(forms) = &mut self.forms {
                forms.push(forms[index]);
            }
        }
        if let Some(node) = self.nodes.get_mut(copy as usize) {
            node.parent = slot.parent;
            node.key = slot.key;
            node.line = slot.line;
        }
        Ok(())
    }

    fn leaf(&mut self, slot: Slot, text: String) -> Result<(), Reason> {
        self.scalar(slot, text, Form::Plain)
    }

    fn scalar_form(&self) -> Form {
        match self.cursor.peek() {
            b'"' | b'\'' => Form::Text,
            _ => Form::Plain,
        }
    }

    fn scalar(&mut self, slot: Slot, text: String, form: Form) -> Result<(), Reason> {
        self.push(slot, Some(SettingText::new(text)), form)
            .map(|_| ())
    }

    /// Adds a map or a list and goes one level down.
    fn enter(&mut self, slot: Slot, form: Form) -> Result<u32, Reason> {
        self.depth += 1;
        if self.depth > Limits::DEPTH {
            return Err(Reason::TooDeep);
        }
        self.push(slot, None, form)
    }

    fn push(&mut self, slot: Slot, value: Option<SettingText>, form: Form) -> Result<u32, Reason> {
        let index = self.next_index()?;
        if let Some(forms) = &mut self.forms {
            forms.push(form);
        }
        self.nodes.push(YamlNode {
            parent: slot.parent,
            key: slot.key,
            value,
            tag: None,
            line: slot.line,
        });
        Ok(index)
    }

    fn next_index(&self) -> Result<u32, Reason> {
        u32::try_from(self.nodes.len()).map_err(|_error| Reason::TooLarge)
    }

    /// Moves over spaces, breaks and comments.
    fn skip(&mut self) {
        loop {
            self.cursor.take(|byte| byte == b' ' || is_break(byte));
            if self.cursor.peek() != b'#' {
                return;
            }
            self.cursor.take(|byte| !is_break(byte));
        }
    }

    fn take_spaces(&mut self) {
        self.cursor.take(|byte| byte == b' ');
    }

    fn at_item(&self) -> bool {
        self.cursor.peek() == b'-' && is_blank(self.cursor.peek_at(1))
    }

    fn at_value(&self) -> bool {
        self.cursor.peek() == b':' && is_blank(self.cursor.peek_at(1))
    }

    fn at_any_marker(&self) -> bool {
        self.at_marker("---") || self.at_marker("...")
    }

    fn at_marker(&self, marker: &str) -> bool {
        self.cursor.column() == 0
            && self.cursor.starts_with(marker)
            && is_blank(self.cursor.peek_at(3))
    }
}

/// The properties of a node, which has them once.
fn one_of<'a>(outer: Properties<'a>, own: Properties<'a>) -> Result<Properties<'a>, Reason> {
    if outer.is_empty() {
        return Ok(own);
    }
    own.is_empty().then_some(outer).ok_or(Reason::UnknownForm)
}

#[cfg(test)]
mod tests;
