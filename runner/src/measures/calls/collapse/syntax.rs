//! Error constructors and the outward values chosen in handlers.
use super::{FileText, Notes, Reason};
use crate::engine::facts::{SourceLanguage, TokenKind};
use crate::measures::marks::code::Code;
use std::collections::HashSet;

pub(super) const RAISE: u16 = 75;
pub(super) const PATTERN: u16 = 76;
pub(super) const REPLY: u16 = 77;
pub(super) const OPAQUE: u16 = 78;
pub(super) const HANDLER: u16 = 79;

// Bound the lookahead even on unfinished statements. Keep literal messages in
// the key so two answers with the same status can still be told apart.
fn result(code: &Code<'_>, mut start: u32) -> Option<String> {
    while matches!(code.text(start), "return" | "throw" | "new")
        || (code.text(start) == "{" && code.file.language == SourceLanguage::Rust)
    {
        start += 1;
    }
    if code.is_name(start)
        && code.text(start + 1) == "("
        && code.text(start).starts_with(char::is_lowercase)
    {
        return None;
    }
    let mut key = String::new();
    let mut depth = 0u32;
    for i in start..start + 64 {
        let text = code.text(i);
        if depth == 0
            && (matches!(text, ";" | "}" | ")" | "else")
                || (text == "," && code.file.language != SourceLanguage::Go)
                || matches!(code.kind(i), TokenKind::LineEnd | TokenKind::End))
        {
            return (!key.is_empty()).then_some(key);
        }
        match text {
            "(" | "{" | "[" => depth += 1,
            ")" | "}" | "]" => depth = depth.checked_sub(1)?,
            _ => {}
        }
        if !matches!(code.kind(i), TokenKind::LineEnd) {
            key.push_str(text);
        }
    }
    None
}

#[derive(Default)]
struct Handler {
    row: u32,
    until: u32,
    active: bool,
    pending: bool,
}

fn named<'a>(code: &Code<'a>, start: u32) -> Option<&'a str> {
    let mut i = start;
    while i < start + 16 && matches!(code.text(i + 1), "." | "::") {
        i += 2;
    }
    let name = code.text(i);
    (code.is_name(i)
        && name.starts_with(char::is_uppercase)
        && !matches!(name, "Error" | "Box" | "String"))
    .then_some(name)
}
fn error_type(name: &str) -> bool {
    name.starts_with(char::is_uppercase)
        && ["Error", "Err", "Failure", "Fail"]
            .iter()
            .any(|suffix| name.ends_with(suffix))
}
fn go_error(name: &str, constants: &HashSet<&str>) -> bool {
    constants.contains(name)
        || name
            .strip_prefix("Err")
            .is_some_and(|s| s.starts_with(char::is_uppercase))
        || name.ends_with("Error")
}

impl Handler {
    fn reply(
        &mut self,
        code: &Code<'_>,
        notes: &mut Notes<'_>,
        row: u32,
        start: u32,
    ) -> Result<(), Reason> {
        let answer = result(code, start);
        self.pending = false;
        if matches!(
            answer.as_deref(),
            Some("err" | "e" | "error" | "Err(err)" | "Err(e)")
        ) {
            return Ok(());
        }
        notes.add(
            if answer.is_some() { REPLY } else { OPAQUE },
            row,
            answer.as_deref(),
            0,
        )
    }
    fn begin(&mut self, notes: &mut Notes<'_>, row: u32, last: u32) -> Result<(), Reason> {
        self.until = last;
        self.active = true;
        notes.add(HANDLER, row, None, 0)
    }
    fn pattern(
        &mut self,
        notes: &mut Notes<'_>,
        row: u32,
        name: Option<&str>,
    ) -> Result<(), Reason> {
        self.pending = true;
        notes.add(PATTERN, row, name, 0)
    }
    fn rust(&mut self, code: &Code<'_>, notes: &mut Notes<'_>, i: u32) -> Result<(), Reason> {
        let row = self.row;
        let word = code.text(i);
        let next = code.text(i + 1);
        let prior = code.text(i.wrapping_sub(1));

        if !self.active
            && error_type(word)
            && next == "::"
            && matches!(prior, "return" | "{" | "}" | "=>" | ";")
            && !matches!(code.text(i + 3), "=>" | "|")
        {
            notes.add(RAISE, row, named(code, i), 0)?;
        }
        if word == "map_err" && next == "(" {
            let start = i + 2;
            self.begin(notes, row, code.close(i + 1))?;
            if code.text(start) == "|" && code.text(start + 2) == "|" {
                return self.reply(code, notes, row, start + 3);
            }
            return notes.add(OPAQUE, row, None, 0);
        }
        if word == "Err" && next == "(" && !self.active {
            let end = code.close(i + 1);
            let kind = named(code, i + 2);
            if matches!(code.text(end + 1), "=>" | "|") {
                self.pattern(notes, row, kind)?;
            } else if !matches!(code.text(i + 2), "e" | "err" | "error") {
                notes.add(if kind.is_some() { RAISE } else { OPAQUE }, row, kind, 0)?;
            }
        }
        if matches!(word, "=>" | "|") && !self.active {
            if code.text(i.wrapping_sub(2)) == "::"
                && prior.starts_with(char::is_uppercase)
                && error_type(code.text(i.wrapping_sub(3)))
            {
                self.pattern(notes, row, Some(prior))?;
            }
            if word == "=>" && self.pending {
                let last = (i + 1..i + 65)
                    .find(|&j| matches!(code.text(j), "," | "}"))
                    .unwrap_or(i + 64);
                self.begin(notes, row, last)?;
                self.reply(code, notes, row, i + 1)?;
            }
        }
        Ok(())
    }
    fn typescript(&mut self, code: &Code<'_>, notes: &mut Notes<'_>, i: u32) -> Result<(), Reason> {
        let row = self.row;
        let word = code.text(i);
        let next = code.text(i + 1);

        if word == "catch" {
            let brace = if next == "(" {
                code.close(i + 1) + 1
            } else {
                i + 1
            };
            self.begin(notes, row, code.close(brace))?;
        }
        if !self.active && word == "return" && error_type(next) && code.text(i + 2) == "." {
            notes.add(RAISE, row, named(code, i + 1), 0)?;
        }
        if word == "case" && error_type(next) && !self.active {
            notes.add(HANDLER, row, None, 0)?;
            self.pattern(notes, row, named(code, i + 1))?;
        }
        if self.active && matches!(word, "instanceof" | "case") {
            self.pattern(notes, row, named(code, i + 1))?;
        }
        if (self.active || self.pending) && matches!(word, "return" | "throw") {
            self.reply(code, notes, row, i + 1)?;
        } else if word == "throw" {
            let kind = named(code, i + 1 + u32::from(next == "new"));
            notes.add(if kind.is_some() { RAISE } else { OPAQUE }, row, kind, 0)?;
        }
        Ok(())
    }
    fn go(
        &mut self,
        code: &Code<'_>,
        notes: &mut Notes<'_>,
        constants: &HashSet<&str>,
        i: u32,
    ) -> Result<(), Reason> {
        let row = self.row;
        let word = code.text(i);
        let next = code.text(i + 1);
        let prior = code.text(i.wrapping_sub(1));

        if ((word == "!=" && next == "nil" && prior.to_lowercase().contains("err"))
            || (word == "switch" && next.to_lowercase().contains("err"))
            || (word == "Is" && prior == "."))
            && let Some(brace) = (i + 1..i + 33).find(|&j| code.text(j) == "{")
        {
            self.begin(notes, row, code.close(brace))?;
        }
        if go_error(word, constants)
            && (prior == "case"
                || (prior == "," && self.pending)
                || (matches!(prior, "==" | ",") && self.active))
        {
            if !self.active {
                notes.add(HANDLER, row, None, 0)?;
            }
            self.pattern(notes, row, Some(word))?;
        }
        if word == "return" {
            if self.active || self.pending {
                return self.reply(code, notes, row, i + 1);
            }
            for j in i + 1..i + 17 {
                let value = code.text(j);
                if matches!(value, ";" | "}" | "(")
                    || matches!(code.kind(j), TokenKind::LineEnd | TokenKind::End)
                {
                    break;
                }
                if go_error(value, constants) {
                    return notes.add(RAISE, row, Some(value), 0);
                }
                if value == "errors" && code.text(j + 2) == "New" {
                    return notes.add(OPAQUE, row, None, 0);
                }
            }
        }
        Ok(())
    }
}

pub(in crate::measures::calls) fn note(
    file: &FileText<'_>,
    notes: &mut Notes<'_>,
) -> Result<(), Reason> {
    if file.language == SourceLanguage::Python {
        return Ok(());
    }
    let code = Code::new(file);
    // Typed constants can carry errors without an Err prefix on each value.
    let mut constants = HashSet::new();
    if file.language == SourceLanguage::Go {
        for i in 0..code.len() {
            if code.is_name(i) && error_type(code.text(i + 1)) && code.text(i + 2) == "=" {
                constants.insert(code.text(i));
            }
        }
    }
    let mut functions = (0u32..).zip(&file.tree.functions).peekable();
    let mut owners = Vec::<(u32, Handler)>::new();
    for token in 0..code.len() {
        while owners.last().is_some_and(|own| own.0 < token) {
            owners.pop();
        }
        while let Some((row, f)) = functions.next_if(|(_, f)| f.span.first <= token) {
            owners.push((
                f.span.last,
                Handler {
                    row,
                    ..Handler::default()
                },
            ));
        }
        if let Some((_, state)) = owners.last_mut()
            && !code.is_test(token)
        {
            if state.active && token > state.until {
                state.active = false;
            }
            match file.language {
                SourceLanguage::Rust => state.rust(&code, notes, token),
                SourceLanguage::TypeScript
                | SourceLanguage::Script
                | SourceLanguage::JavaScript => state.typescript(&code, notes, token),
                SourceLanguage::Go => state.go(&code, notes, &constants, token),
                SourceLanguage::Python => Ok(()),
            }?;
        }
    }
    Ok(())
}
