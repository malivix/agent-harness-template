//! Reads files with names and values: TOML, JSON, INI and `.env`.

mod json;
mod lines;
mod node;
mod toml;
mod types;
pub(crate) use types::{SettingType, setting_types};

use std::sync::Arc;

use super::{FormatFile, Formats, SettingEntry, SettingFile, SettingText};
use crate::engine::answer::Reason;
use crate::engine::{Fuel, Work};
pub(super) use json::parse as json;
pub(super) use node::{Node, Value};
pub(super) use toml::parse as toml;

/// A flat public list. Keep the line of each identifier and its decoded text.
pub(crate) fn published_texts(text: &str) -> Result<Vec<SettingEntry>, Reason> {
    let parsed = toml(text)?;
    if parsed.fields().is_empty() {
        return Ok(Vec::new());
    }
    if parsed
        .fields()
        .iter()
        .any(|(_, node)| node.text().is_none_or(|s| s.trim().is_empty()))
    {
        return Err(Reason::UnknownForm);
    }
    flat(&parsed, text)
}

/// A name repeats all names around it. In the public projects of the tests they take at most 6
/// times the text, and a deep file with long names must not fill the memory.
const NAME_BYTES: u64 = 16;

/// Adds the rows of `file` to `Formats::settings`, or nothing with the reason. It never guesses: a form
/// that it does not know is [`Reason::UnknownForm`].
pub(super) fn read(file: &FormatFile<'_>, _work: &Work, into: &mut Formats) -> Result<(), Reason> {
    let ending = file.path.extension().and_then(|ending| ending.to_str());
    let entries = match ending {
        Some("toml") => flat(&toml(file.text)?, file.text)?,
        Some("json") => flat(&json(file.text)?, file.text)?,
        Some("ini" | "cfg") => lines::ini(file.text, fuel_for_names(file.text))?,
        Some("properties") => lines::properties(file.text)?,
        // `.env`, `.env.example` and `prod.env`.
        _ => lines::env(file.text)?,
    };
    into.settings.push(SettingFile {
        path: Arc::clone(file.path),
        entries,
    });
    Ok(())
}

fn fuel_for_names(text: &str) -> Fuel {
    let bytes = u64::try_from(text.len()).unwrap_or(u64::MAX);
    Fuel::new(bytes.saturating_mul(NAME_BYTES).saturating_add(1_000))
}

/// The values with all names around them. An empty list or table is a value too: `[]`, `{}`.
fn flat(root: &Node<'_>, text: &str) -> Result<Vec<SettingEntry>, Reason> {
    let mut found = Flat {
        name: String::new(),
        entries: Vec::new(),
        fuel: fuel_for_names(text),
    };
    found.add(root)?;
    Ok(found.entries)
}

struct Flat {
    /// The names down to the open value.
    name: String,
    entries: Vec<SettingEntry>,
    fuel: Fuel,
}

impl Flat {
    fn add(&mut self, node: &Node<'_>) -> Result<(), Reason> {
        let value = match &node.value {
            Value::Text(text) | Value::Plain(text) => text.as_ref(),
            Value::List(items) if items.is_empty() => "[]",
            Value::Table(fields) if fields.is_empty() => "{}",
            Value::List(items) => {
                let mut items = items.iter().enumerate();
                return items.try_for_each(|(at, item)| self.below(&at.to_string(), item));
            }
            Value::Table(fields) => {
                return fields
                    .iter()
                    .try_for_each(|(key, own)| self.below(key, own));
            }
        };
        self.fuel.draw(self.name.len() as u64)?;
        self.entries.push(SettingEntry {
            name: self.name.clone(),
            value: SettingText::new(value),
            line: node.line,
        });
        Ok(())
    }

    fn below(&mut self, key: &str, node: &Node<'_>) -> Result<(), Reason> {
        let end = self.name.len();
        if end > 0 {
            self.name.push('.');
        }
        self.name.push_str(key);
        self.add(node)?;
        self.name.truncate(end);
        Ok(())
    }
}

#[cfg(test)]
mod tests;
