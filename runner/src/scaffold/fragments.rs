//! Merges a fragment into a project file (owner class `merged`). A TOML target gets each table
//! of the fragment that it lacks, with the comments above it; any other target gets each
//! fragment line it lacks. Both merges add only, so a second run changes nothing.

use std::path::Path;

use super::config;
use super::toml_text::set_key;
use crate::exit::HarnessError;
use crate::pack::render::inline;

/// `current` with the missing parts of `fragment` added; the target is TOML when `path` ends
/// in `.toml`.
///
/// # Errors
///
/// Returns [`HarnessError::Config`] when a TOML target or fragment does not parse.
pub fn merge(path: &str, current: Option<&str>, fragment: &str) -> Result<String, HarnessError> {
    if Path::new(path)
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("toml"))
    {
        merge_tables(path, current, fragment)
    } else {
        Ok(merge_lines(current, fragment))
    }
}

/// `current` with each non-blank `fragment` line it lacks, in fragment order, above the
/// project's own lines.
#[must_use]
pub fn merge_lines(current: Option<&str>, fragment: &str) -> String {
    let current = current.unwrap_or_default();
    let have: Vec<&str> = current.lines().map(str::trim).collect();
    let missing: Vec<&str> = fragment
        .lines()
        .filter(|line| !line.trim().is_empty() && !have.contains(&line.trim()))
        .collect();
    if missing.is_empty() {
        return current.to_owned();
    }
    let added: String = missing.iter().flat_map(|line| [line, "\n"]).collect();
    // Git takes the last rule that matches, so the project's own rules stay below the template's.
    // A file that has the first line of the fragment was merged before: go on from there.
    let merged_before = fragment
        .lines()
        .next()
        .is_some_and(|line| have.contains(&line.trim()));
    if !merged_before {
        return format!("{added}{current}");
    }
    let wanted: Vec<&str> = fragment
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    let after = have
        .iter()
        .rposition(|line| wanted.contains(line))
        .map_or(0, |at| at + 1);
    let mut out: String = current.split_inclusive('\n').take(after).collect();
    if !out.ends_with('\n') {
        out.push('\n');
    }
    out.push_str(&added);
    out.extend(current.split_inclusive('\n').skip(after));
    out
}

/// The sections of a TOML fragment: each `[table]` header with the comment lines above it and
/// the lines after it. Lines before the first section's comments are dropped.
fn sections(fragment: &str) -> Vec<(String, String)> {
    let lines: Vec<&str> = fragment.lines().collect();
    let mut found = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        let trimmed = line.trim();
        if !trimmed.starts_with('[') || trimmed.starts_with("[[") {
            continue;
        }
        let mut begin = index;
        while begin > 0
            && lines
                .get(begin - 1)
                .is_some_and(|above| above.trim_start().starts_with('#'))
        {
            begin -= 1;
        }
        found.push((index, begin, trimmed.to_owned()));
    }
    let mut out = Vec::new();
    for (position, (_, begin, header)) in found.iter().enumerate() {
        let end = found.get(position + 1).map_or(lines.len(), |next| next.1);
        let body = lines.get(*begin..end).unwrap_or_default().join("\n");
        out.push((header.clone(), body.trim_end().to_owned()));
    }
    out
}

/// The key path of a `[a.b."c"]` header.
fn header_path(header: &str) -> Vec<String> {
    let mut path = Vec::new();
    let Ok(mut table) = toml::from_str::<toml::Table>(header) else {
        return path;
    };
    while table.len() == 1 {
        let Some((key, value)) = table.into_iter().next() else {
            break;
        };
        path.push(key);
        match value {
            toml::Value::Table(inner) => table = inner,
            toml::Value::String(_)
            | toml::Value::Integer(_)
            | toml::Value::Float(_)
            | toml::Value::Boolean(_)
            | toml::Value::Datetime(_)
            | toml::Value::Array(_) => break,
        }
    }
    path
}

fn has_path(table: &toml::Table, path: &[String]) -> bool {
    let mut current = table;
    for key in path {
        match current.get(key) {
            Some(toml::Value::Table(inner)) => current = inner,
            Some(_) => return true,
            None => return false,
        }
    }
    true
}

fn table_at<'a>(table: &'a toml::Table, path: &[String]) -> Option<&'a toml::Table> {
    path.iter().try_fold(table, |current, key| {
        current.get(key).and_then(toml::Value::as_table)
    })
}

/// `out` with each plain key of the fragment section `body` that the project's table at `key`
/// lacks; a key the project set is never touched.
fn missing_keys(
    mut out: String,
    parsed: &toml::Table,
    header: &str,
    body: &str,
    key: &[String],
) -> String {
    let (Some(have), Ok(section)) = (table_at(parsed, key), toml::from_str::<toml::Table>(body))
    else {
        return out;
    };
    let Some(wanted) = table_at(&section, key) else {
        return out;
    };
    let name = header.trim().trim_start_matches('[').trim_end_matches(']');
    let name: Vec<&str> = name.split('.').map(str::trim).collect();
    for (item, value) in wanted {
        if !value.is_table() && !have.contains_key(item) {
            let text = set_key(&out, &name.join("."), item, &inline(value));
            text.trim_end_matches('\n').clone_into(&mut out);
        }
    }
    out
}

fn merge_tables(path: &str, current: Option<&str>, fragment: &str) -> Result<String, HarnessError> {
    let text = current.unwrap_or_default();
    let parsed: toml::Table = toml::from_str(text)
        .map_err(|error| config(path, format!("cannot merge into it: {error}")))?;
    let mut out = text.trim_end_matches('\n').to_owned();
    for (header, body) in sections(fragment) {
        let key = header_path(&header);
        if key.is_empty() {
            continue;
        }
        if has_path(&parsed, &key) {
            out = missing_keys(out, &parsed, &header, &body, &key);
            continue;
        }
        if !out.is_empty() {
            out.push_str("\n\n");
        }
        out.push_str(&body);
    }
    out.push('\n');
    toml::from_str::<toml::Table>(&out)
        .map_err(|error| config(path, format!("the merged file does not parse: {error}")))?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_merge_once() {
        let once = merge_lines(Some("target/\n.env\n"), "# rust\ntarget/\n*.snap\n");
        assert_eq!(once, "# rust\n*.snap\ntarget/\n.env\n");
        assert_eq!(merge_lines(Some(&once), "# rust\ntarget/\n*.snap\n"), once);
        assert_eq!(merge_lines(None, "a\n"), "a\n");
        // A line that a later template adds goes to the others, also above the project's rules.
        let own = "# rust\n*.snap\n!keep.snap\n";
        let later = merge_lines(Some(own), "# rust\n*.snap\n*.tmp\n");
        assert_eq!(later, "# rust\n*.snap\n*.tmp\n!keep.snap\n");
        assert_eq!(merge_lines(Some("# rust"), "# rust\na\n"), "# rust\na\n");
    }

    #[test]
    fn tables_merge_only_when_missing() {
        let fragment = "# top\n\n[workspace]\nresolver = \"3\"\n\n# dev\n[profile.dev]\n\
                        debug = 0\n\n[profile.dev.package.\"*\"]\ndebug = false\n";
        let current = "[package]\nname = \"a\"\n\n[profile.dev]\ndebug = 2\n";
        let merged = merge("Cargo.toml", Some(current), fragment).unwrap();
        assert!(merged.contains("[workspace]\nresolver = \"3\""), "{merged}");
        assert!(
            merged.contains("debug = 2") && !merged.contains("debug = 0"),
            "{merged}"
        );
        let into_workspace =
            merge("Cargo.toml", Some("[workspace]\nmembers = []\n"), fragment).unwrap();
        assert_eq!(
            into_workspace.matches("[workspace]").count(),
            1,
            "{into_workspace}"
        );
        assert!(
            into_workspace.contains("members = []\nresolver = \"3\""),
            "{into_workspace}"
        );
        assert!(merged.contains("[profile.dev.package.\"*\"]"), "{merged}");
        assert!(!merged.contains("# top"));
        assert_eq!(
            merge("Cargo.toml", Some(&merged), fragment).unwrap(),
            merged
        );
    }
}
