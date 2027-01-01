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
        "messages" => Some("messages"),
        "semver" => Some("semver"),
        "buf" => Some("buf"),
        "apidiff" => Some("apidiff"),
        "vulture" => Some("vulture"),
        "deadcode" => Some("deadcode"),
        "tsc" => Some("tsc"),
        _ => None,
    }
}

pub(super) fn read(tool: Option<&str>, text: &str) -> Result<Seen, Reason> {
    if text.trim().is_empty() {
        return Err(Reason::NothingShown);
    }
    if !text.ends_with('\n') {
        return Err(Reason::ReportCut);
    }
    if tool == Some("semver") {
        return semver(text);
    }
    let parse = match tool {
        Some("messages") => message,
        Some("buf") => buf,
        Some("apidiff") => apidiff,
        Some("vulture") => vulture,
        Some("tsc") => typescript,
        Some("deadcode") => go,
        _ => return Err(Reason::UnknownForm),
    };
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

/// Buf emits a line of JSON per file diagnostic. Discard arbitrary message text.
fn buf(line: &str) -> Result<Fact, Reason> {
    #[derive(serde::Deserialize)]
    struct Diagnostic {
        path: String,
        start_line: u32,
        #[serde(rename = "type")]
        rule: String,
        message: String,
    }
    let bad = Reason::UnknownForm;
    let Ok(d) = serde_json::from_str::<Diagnostic>(line) else {
        return Err(bad);
    };
    let valid = |s: &str| {
        s.starts_with(|c: char| c == '_' || c.is_ascii_alphabetic())
            && s.bytes().all(|c| c == b'_' || c.is_ascii_alphanumeric())
    };
    let parts: Vec<_> = d.message.splitn(12, '"').collect();
    let (kind, id, name, owner) = match (d.rule.as_str(), parts.as_slice()) {
        (
            "FIELD_NO_DELETE",
            [
                "Previously present field ",
                id,
                " with name ",
                name,
                " on message ",
                owner,
                " was deleted.",
            ],
        ) => ("removed".to_owned(), *id, *name, *owner),
        (
            "FIELD_SAME_TYPE",
            [
                "Field ",
                id,
                " with name ",
                name,
                " on message ",
                owner,
                " changed type from ",
                a,
                " to ",
                b,
                ".",
            ],
        ) if a != b && valid(a) && valid(b) => (format!("changed:{a}:{b}"), *id, *name, *owner),
        _ => return Err(bad),
    };
    if Path::new(&d.path).extension().and_then(|e| e.to_str()) != Some("proto")
        || !valid(owner)
        || !valid(name)
    {
        return Err(bad);
    }
    let mut entry = fact(&d.path, &d.start_line.to_string(), "buf", name)?;
    entry.name = format!("buf:{kind}:{owner}:{}:{name}", number(id)?);
    "Buf reports an incompatible message field".clone_into(&mut entry.words);
    Ok(entry)
}

/// Only complete function removal blocks for the crate root can be matched.
/// Keep the symbol and previous line. A build path never leaves the reader.
fn semver(text: &str) -> Result<Seen, Reason> {
    let mut lines = text.lines().filter(|s| !s.is_empty());
    let bad = Reason::UnknownForm;
    if lines.next() != Some("--- failure function_missing: pub fn removed or renamed ---")
        || lines.next() != Some("Description:")
        || !lines.next().is_some_and(|s| {
            s.starts_with("A publicly-visible function cannot be imported by its prior path.")
        })
        || lines.next()
            != Some(
                "        ref: https://doc.rust-lang.org/cargo/reference/semver.html#item-remove",
            )
        || !lines.next().is_some_and(|s| {
            s.starts_with("       impl: https://github.com/obi1kenobi/cargo-semver-checks/tree/")
                && s.ends_with("/src/lints/function_missing.ron")
        })
        || lines.next() != Some("Failed in:")
    {
        return Err(bad);
    }
    let mut facts = Vec::new();
    for line in lines {
        let (function, location) = line
            .strip_prefix("  function ")
            .and_then(|s| s.split_once(", previously in file "))
            .ok_or(bad)?;
        let (package, name) = function.split_once("::").ok_or(bad)?;
        let valid = |s: &str| !s.is_empty() && s.chars().all(|c| c == '_' || c.is_alphanumeric());
        let (file, row) = location.rsplit_once(':').ok_or(bad)?;
        if !valid(package) || !valid(name) || !Path::new(file).ends_with("src/lib.rs") {
            return Err(bad);
        }
        facts.push(Fact {
            name: format!("semver:{}:{package}:{name}", number(row)?),
            words: "cargo-semver-checks reports a removed public function".to_owned(),
            value: 1.0,
            ..Fact::default()
        });
    }
    if facts.is_empty() {
        return Err(Reason::NothingShown);
    }
    Ok(Seen {
        facts,
        ..Seen::default()
    })
}

/// A result belongs to one ordered pair of exact schema versions.
fn message(line: &str) -> Result<Fact, Reason> {
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Record {
        tool: String,
        writer: String,
        reader: String,
        result: String,
    }
    let Ok(data) = serde_json::from_str::<Record>(line) else {
        return Err(Reason::UnknownForm);
    };
    let digest = |s: &str| {
        s.len() == 64
            && s.bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    };
    if !digest(&data.reader)
        || !digest(&data.writer)
        || !matches!(
            (data.tool.as_str(), data.result.as_str()),
            ("avro-1.12.1", "compatible" | "incompatible") | ("jsonschema-4.25.1", "incompatible")
        )
    {
        return Err(Reason::UnknownForm);
    }
    Ok(Fact {
        name: format!(
            "{}:{}:{}:{}",
            data.tool, data.writer, data.reader, data.result
        ),
        unit: Some("schema-pair"),
        value: 1.0,
        ..Fact::default()
    })
}
