//! Diagnostics from plain-text tools. An empty listing cannot show that
//! even one file was read. Keep the site and rule, never the source excerpt.

use super::{Fact, Seen};
use crate::engine::answer::Reason;
use std::path::{Component, Path};

pub(super) fn tool(path: &Path) -> Option<&'static str> {
    if path.extension()?.to_str()? != "txt" {
        return None;
    }
    let stem = path.file_stem()?.to_str()?;
    match stem
        .strip_suffix(".base")
        .unwrap_or(stem)
        .rsplit('.')
        .next()?
    {
        "apidiff" => Some("apidiff"),
        "vulture" => Some("vulture"),
        "deadcode" => Some("deadcode"),
        "tsc" => Some("tsc"),
        _ => None,
    }
}

pub(super) fn read(tool: Option<&str>, text: &str) -> Result<Seen, Reason> {
    let parse = match tool {
        Some("apidiff") => apidiff,
        Some("vulture") => vulture,
        Some("tsc") => typescript,
        Some("deadcode") => go,
        _ => return Err(Reason::UnknownForm),
    };
    if text.trim().is_empty() {
        return Err(Reason::NothingShown);
    }
    if !text.ends_with('\n') {
        return Err(Reason::ReportCut);
    }
    let facts = text
        .lines()
        .filter(|line| !line.is_empty())
        .map(parse)
        .collect::<Result<Vec<_>, Reason>>()?;
    Ok(Seen {
        facts,
        ..Seen::default()
    })
}

fn number(value: &str) -> Result<u32, Reason> {
    value
        .parse()
        .ok()
        .filter(|n| *n > 0)
        .ok_or(Reason::UnknownForm)
}

fn fact(raw: &str, line: &str, rule: &str, name: &str) -> Result<Fact, Reason> {
    let file = Path::new(raw);
    let path = file.strip_prefix(".").unwrap_or(file);
    if path.as_os_str().is_empty()
        || path
            .components()
            .any(|c| !matches!(c, Component::Normal(_)))
        || name.is_empty()
        || !name
            .chars()
            .all(|c| c == '_' || c == '$' || c.is_alphanumeric())
    {
        return Err(Reason::UnknownForm);
    }
    Ok(Fact {
        name: format!("{rule}:{name}"),
        words: format!("{rule} reports an unused name"),
        line: Some(number(line)?),
        path: Some(path.to_string_lossy().into_owned()),
        value: 1.0,
        ..Fact::default()
    })
}

fn vulture(text: &str) -> Result<Fact, Reason> {
    let (site, rest) = text.rsplit_once(": unused ").ok_or(Reason::UnknownForm)?;
    let (path, line) = site.rsplit_once(':').ok_or(Reason::UnknownForm)?;
    let (kind, rest) = rest.split_once(" '").ok_or(Reason::UnknownForm)?;
    if !matches!(
        kind,
        "function" | "class" | "method" | "variable" | "attribute" | "property" | "import"
    ) {
        return Err(Reason::UnknownForm);
    }
    let (name, confidence) = rest.split_once("' (").ok_or(Reason::UnknownForm)?;
    let confidence = confidence
        .strip_suffix("% confidence)")
        .ok_or(Reason::UnknownForm)?;
    if number(confidence)? > 100 {
        return Err(Reason::UnknownForm);
    }
    fact(path, line, "vulture", name)
}

fn typescript(text: &str) -> Result<Fact, Reason> {
    let (site, message) = text
        .rsplit_once("): error TS6133: '")
        .ok_or(Reason::UnknownForm)?;
    let (path, position) = site.rsplit_once('(').ok_or(Reason::UnknownForm)?;
    let (line, column) = position.split_once(',').ok_or(Reason::UnknownForm)?;
    number(column)?;
    let name = message
        .strip_suffix("' is declared but its value is never read.")
        .ok_or(Reason::UnknownForm)?;
    fact(path, line, "TS6133", name)
}

fn go(text: &str) -> Result<Fact, Reason> {
    let (site, func) = text
        .rsplit_once(": unreachable func: ")
        .ok_or(Reason::UnknownForm)?;
    let (start, column) = site.rsplit_once(':').ok_or(Reason::UnknownForm)?;
    let (path, line) = start.rsplit_once(':').ok_or(Reason::UnknownForm)?;
    number(column)?;
    let name = func.rsplit('.').next().ok_or(Reason::UnknownForm)?;
    fact(path, line, "deadcode", name)
}

/// Only the exported name and the kind of break are evidence. Do not copy
/// arbitrary signatures or diagnostics from the report into the profile.
fn apidiff(line: &str) -> Result<Fact, Reason> {
    let bad = Reason::UnknownForm;
    let (name, reason) = line
        .strip_prefix("- ")
        .and_then(|s| s.split_once(": "))
        .ok_or(bad)?;
    if !name.starts_with(char::is_uppercase)
        || !name.chars().all(|c| c == '_' || c.is_alphanumeric())
    {
        return Err(bad);
    }
    let change = if reason == "removed" {
        "removed"
    } else if let Some((old, new)) = reason
        .strip_prefix("changed from ")
        .and_then(|s| s.split_once(" to "))
        && !old.trim().is_empty()
        && !new.trim().is_empty()
        && old != new
    {
        "changed"
    } else {
        return Err(bad);
    };
    Ok(Fact {
        name: format!("apidiff:{change}:{name}"),
        words: "apidiff reports an incompatible declaration".to_owned(),
        value: 1.0,
        ..Fact::default()
    })
}
