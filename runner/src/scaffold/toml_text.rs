//! Edits a TOML file as text, so its comments and key order stay: set a key, remove a key,
//! append a block. A table is named as its header spells it (`docs`, `hooks`); `""` is the top
//! level. A key's value may span lines; it ends at the first line where the text so far parses.

/// The `[start, end)` line range of the body of `table`: after its header, up to the next
/// header. The top level runs from the first line to the first header.
fn section(lines: &[&str], table: &str) -> Option<(usize, usize)> {
    let start = if table.is_empty() {
        0
    } else {
        lines
            .iter()
            .position(|line| header_name(line).as_deref() == Some(table))?
            + 1
    };
    // An array element such as `["git"]` also looks like a table header.
    // A header can start only after all the preceding values are complete.
    let end = lines
        .iter()
        .enumerate()
        .skip(start)
        .find(|(index, line)| {
            line.trim_start().starts_with('[')
                && toml::from_str::<toml::Table>(&lines[start..*index].join("\n")).is_ok()
        })
        .map_or(lines.len(), |(index, _)| index);
    Some((start, end))
}

/// The table name of a `[table]` header line; `None` for other lines and for `[[array]]`.
fn header_name(line: &str) -> Option<String> {
    let text = line.trim();
    let text = text.split_once('#').map_or(text, |(head, _)| head).trim();
    if text.starts_with("[[") {
        return None;
    }
    let inner = text.strip_prefix('[')?.strip_suffix(']')?;
    Some(
        inner
            .split('.')
            .map(str::trim)
            .collect::<Vec<_>>()
            .join("."),
    )
}

/// The `[first, last)` line range of `key` inside `range`.
fn key_span(lines: &[&str], range: (usize, usize), key: &str) -> Option<(usize, usize)> {
    let (start, end) = range;
    let double = format!("\"{key}\"");
    let single = format!("'{key}'");
    let first = (start..end).find(|index| {
        lines
            .get(*index)
            .and_then(|line| line.split_once('='))
            .is_some_and(|(name, _)| [key, &double, &single].contains(&name.trim()))
    })?;
    let last = (first + 1..=end).find(|stop| {
        let text = lines.get(first..*stop).unwrap_or_default().join("\n");
        toml::from_str::<toml::Table>(&text).is_ok()
    })?;
    Some((first, last))
}

/// The comment at the end of the one-line key `line`, with its column.
fn trailing_comment(line: &str) -> Option<(usize, &str)> {
    line.match_indices('#').map(|(at, _)| at).find_map(|at| {
        let head = line.get(..at)?;
        let parses =
            head.ends_with(char::is_whitespace) && toml::from_str::<toml::Table>(head).is_ok();
        parses.then(|| (at, line.get(at..).unwrap_or_default()))
    })
}

/// `text` with `key` of `table` set to `value`, a TOML value as text. An existing one-line key
/// keeps its trailing comment; a missing key goes after the last key line of the table; a
/// missing table is appended.
#[must_use]
pub fn set_key(text: &str, table: &str, key: &str, value: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let new = format!("{key} = {value}");
    let Some(range) = section(&lines, table) else {
        return append(text, &format!("[{table}]\n{new}\n"));
    };
    let mut out: Vec<String> = lines.iter().map(|line| (*line).to_owned()).collect();
    if let Some((first, last)) = key_span(&lines, range, key) {
        let line = match (
            last - first,
            lines.get(first).and_then(|line| trailing_comment(line)),
        ) {
            (1, Some((column, comment))) => {
                let width = column.max(new.len() + 1);
                format!("{new:width$}{comment}")
            }
            _ => new,
        };
        out.splice(first..last, [line]);
    } else {
        let (start, end) = range;
        let at = (start..end)
            .rev()
            .find(|index| {
                lines.get(*index).is_some_and(|line| {
                    let line = line.trim();
                    !line.is_empty() && !line.starts_with('#')
                })
            })
            .map_or(start, |index| index + 1);
        out.splice(at..at, [new]);
    }
    joined(&out)
}

/// Rename a key in place when its destination is free. Preserve its value, comments and order.
pub(super) fn rename_key(text: &str, table: &str, old: &str, new: &str) -> Option<String> {
    let lines: Vec<&str> = text.lines().collect();
    let range = section(&lines, table)?;
    if key_span(&lines, range, new).is_some() {
        return None;
    }
    let (first, _) = key_span(&lines, range, old)?;
    let mut out: Vec<_> = text.split_inclusive('\n').map(str::to_owned).collect();
    let line = out.get_mut(first)?;
    *line = line.replacen(old, new, 1);
    Some(out.concat())
}

/// `text` without `key` of `table`, and the key's value; `text` unchanged when it is missing.
#[must_use]
pub fn remove_key(text: &str, table: &str, key: &str) -> (String, Option<toml::Value>) {
    let lines: Vec<&str> = text.lines().collect();
    let Some((first, last)) = section(&lines, table).and_then(|range| key_span(&lines, range, key))
    else {
        return (text.to_owned(), None);
    };
    let snippet = lines.get(first..last).unwrap_or_default().join("\n");
    let value = toml::from_str::<toml::Table>(&snippet)
        .ok()
        .and_then(|mut parsed| parsed.remove(key));
    let mut out: Vec<String> = lines.iter().map(|line| (*line).to_owned()).collect();
    out.drain(first..last);
    (joined(&out), value)
}

/// `text` with `block` appended after one blank line.
#[must_use]
pub fn append(text: &str, block: &str) -> String {
    let body = text.trim_end_matches('\n');
    if body.is_empty() {
        return block.to_owned();
    }
    format!("{body}\n\n{block}")
}

fn joined(lines: &[String]) -> String {
    let mut text = lines.join("\n");
    text.push('\n');
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "version = 1\n\n[project]\nname = \"example\"   # shown in reports\n\
                        packs = [\n  \"core\",\n]\n\n# the next table\n[docs]\nplans = \"p\"\n";

    #[test]
    fn set_key_keeps_the_comment_and_other_lines() {
        let text = set_key(TEXT, "project", "name", "\"demo\"");
        assert!(
            text.contains("name = \"demo\"      # shown in reports\n"),
            "{text}"
        );
        assert!(text.contains("# the next table\n[docs]"));
        let text = set_key(&text, "project", "packs", "[\"core\", \"rust\"]");
        assert!(
            text.contains("packs = [\"core\", \"rust\"]\n\n# the next table"),
            "{text}"
        );
        let parsed: toml::Table = toml::from_str(&text).unwrap();
        assert_eq!(parsed["project"]["packs"][1].as_str(), Some("rust"));
    }

    #[test]
    fn set_key_adds_a_missing_key_and_table() {
        let text = set_key(TEXT, "project", "license", "\"MIT\"");
        let parsed: toml::Table = toml::from_str(&text).unwrap();
        assert_eq!(parsed["project"]["license"].as_str(), Some("MIT"));
        assert!(
            text.contains("]\nlicense = \"MIT\"\n\n# the next table"),
            "{text}"
        );
        let text = set_key(&text, "ci", "setup", "[]");
        assert!(
            text.ends_with("plans = \"p\"\n\n[ci]\nsetup = []\n"),
            "{text}"
        );
        let text = set_key(&text, "", "version", "2");
        assert!(text.starts_with("version = 2\n"));
    }

    #[test]
    fn remove_key_returns_the_value() {
        let (text, value) = remove_key(TEXT, "project", "packs");
        assert_eq!(
            value,
            Some(toml::Value::Array(vec![toml::Value::String(
                "core".to_owned()
            )]))
        );
        assert!(!text.contains("packs"));
        let (same, none) = remove_key(&text, "docs", "missing");
        assert_eq!((same, none), (text, None));
    }
}
