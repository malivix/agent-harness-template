//! Reads files with one setting in a line: `.env`, INI and `.properties`.

use super::super::{SettingEntry, SettingText};
use crate::engine::Fuel;
use crate::engine::answer::Reason;

/// Reads `.env`: `NAME=value`, with quotes or without. A value over several lines is not known.
pub(super) fn env(text: &str) -> Result<Vec<SettingEntry>, Reason> {
    let mut found = Vec::new();
    for (line, whole) in numbered(text, &['#']) {
        let own = whole.trim();
        let own = own.strip_prefix("export ").unwrap_or(own);
        let (name, value) = own.split_once('=').ok_or(Reason::UnknownForm)?;
        let value = value.trim();
        let quote = value.chars().next().filter(|sign| "\"'`".contains(*sign));
        let value = if let Some(quote) = quote {
            let (value, rest) = value[1..].split_once(quote).ok_or(Reason::UnknownForm)?;
            let rest = rest.trim_start();
            if value.ends_with('\\') || !(rest.is_empty() || rest.starts_with('#')) {
                return Err(Reason::UnknownForm);
            }
            value
        } else {
            value
                .split_once(" #")
                .map_or(value, |(value, _)| value.trim_end())
        };
        found.push(entry(name, value, line));
    }
    Ok(found)
}

/// Reads INI as `configparser` of Python does: a deeper line goes on with the value above it.
/// Each name repeats its section, for `fuel`.
pub(super) fn ini(text: &str, mut fuel: Fuel) -> Result<Vec<SettingEntry>, Reason> {
    let mut found: Vec<(String, String, u32)> = Vec::new();
    let mut section = "";
    // How deep the name of the value stands that can go on.
    let mut open = None;
    for (line, whole) in numbered(text, &['#', ';']) {
        let depth = whole.len() - whole.trim_start().len();
        let own = whole.trim();
        if let (Some(start), Some((_, value, _))) = (open, found.last_mut())
            && depth > start
        {
            value.push('\n');
            value.push_str(own);
            continue;
        }
        if let Some(name) = own.strip_prefix('[') {
            section = name.split_once(']').ok_or(Reason::UnknownForm)?.0;
            open = None;
            continue;
        }
        let (name, value) = own.split_once(['=', ':']).ok_or(Reason::UnknownForm)?;
        fuel.draw(section.len() as u64)?;
        let name = if section.is_empty() {
            name.to_owned()
        } else {
            format!("{section}.{}", name.trim())
        };
        found.push((name, value.trim().to_owned(), line));
        open = Some(depth);
    }
    let rows = found.iter();
    Ok(rows
        .map(|(name, value, line)| entry(name, value, *line))
        .collect())
}

/// Reads `.properties` of Java. A line with an escape is not known.
pub(super) fn properties(text: &str) -> Result<Vec<SettingEntry>, Reason> {
    if text.contains('\\') {
        return Err(Reason::UnknownForm);
    }
    let lines = numbered(text, &['#', '!']).map(|(line, text)| {
        let text = text.trim_start();
        let is_space = |sign: char| matches!(sign, ' ' | '\t');
        let end = text.find(|sign| is_space(sign) || matches!(sign, '=' | ':'));
        let (name, value) = text.split_at(end.unwrap_or(text.len()));
        let value = value.trim_start_matches(is_space);
        let value = value.strip_prefix(['=', ':']).unwrap_or(value);
        entry(name, value.trim_start_matches(is_space), line)
    });
    Ok(lines.collect())
}

/// The lines that hold something, without those that start with one of `signs`.
fn numbered<'a>(text: &'a str, signs: &'a [char]) -> impl Iterator<Item = (u32, &'a str)> {
    (1_u32..).zip(text.lines()).filter(move |(_, line)| {
        let line = line.trim_start();
        !line.is_empty() && !line.starts_with(signs)
    })
}

fn entry(name: &str, value: &str, line: u32) -> SettingEntry {
    SettingEntry {
        name: name.trim().to_owned(),
        value: SettingText::new(value),
        line,
    }
}
