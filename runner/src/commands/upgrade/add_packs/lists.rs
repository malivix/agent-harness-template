//! Extend project arrays at their TOML offsets. Keep quoted keys, comments
//! and the original text of each item, including nested command arrays.

use std::collections::BTreeSet;
use std::ops::Range;

use serde::Deserialize;
use toml::Spanned;

use super::{HarnessError, PROJECT, inline, set_key, string};

type List = Spanned<Vec<Spanned<toml::Value>>>;

#[derive(Default, Deserialize)]
#[serde(default)]
struct Lists {
    packs: Option<List>,
    code_globs: Option<List>,
    path_extensions: Option<List>,
    build_inputs: Option<List>,
    setup: Option<List>,
    rust_components: Option<List>,
    probes: Option<List>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Tables {
    project: Lists,
    commits: Lists,
    docs: Lists,
    scope: Lists,
    ci: Lists,
    doctor: Lists,
}

/// Give the insertion point and the additional text. Keep a trailing
/// comment on the same line as the original item.
fn insertion(text: &str, list: &List, value: &str) -> Option<(Range<usize>, String)> {
    let Some(last) = list.get_ref().last() else {
        let at = list.span().start + 1;
        return Some((at..at, value.to_owned()));
    };
    let end = last.span().end;
    let close = list.span().end.checked_sub(1)?;
    let suffix = text.get(end..close)?;
    let Some((_, indent)) = suffix.rsplit_once('\n') else {
        return Some((end..end, format!(", {value}")));
    };
    let comma = if suffix
        .lines()
        .any(|line| line.trim_start().starts_with(','))
    {
        ""
    } else {
        ","
    };
    Some((end..close, format!("{comma}{suffix}  {value},\n{indent}")))
}

/// Add values to a root or seed list. Only create a key if it is absent.
pub(super) fn extend(
    text: &str,
    table: &str,
    key: &str,
    items: &[toml::Value],
) -> Result<String, HarnessError> {
    let tables: Tables = crate::config::parse_toml(text, std::path::Path::new(PROJECT))?;
    let invalid = || HarnessError::Config {
        path: PROJECT.into(),
        line: None,
        message: format!("cannot extend {table}.{key}"),
    };
    let list = match (table, key) {
        ("project", "packs") => tables.project.packs,
        ("commits", "code_globs") => tables.commits.code_globs,
        ("docs", "path_extensions") => tables.docs.path_extensions,
        ("scope", "build_inputs") => tables.scope.build_inputs,
        ("ci", "setup") => tables.ci.setup,
        ("ci", "rust_components") => tables.ci.rust_components,
        ("doctor", "probes") => tables.doctor.probes,
        _ => return Err(invalid()),
    };
    let values = items.iter().map(inline).collect::<Vec<_>>().join(", ");
    let Some(list) = list else {
        return Ok(set_key(text, table, key, &format!("[{values}]")));
    };
    let (at, extra) = if key == "packs"
        && let Some(core) = list
            .get_ref()
            .iter()
            .find(|item| item.get_ref().as_str() == Some("core"))
    {
        let start = core.span().start;
        (start..start, format!("{values}, "))
    } else {
        insertion(text, &list, &values).ok_or_else(invalid)?
    };
    let before = text.get(..at.start).ok_or_else(invalid)?;
    let after = text.get(at.end..).ok_or_else(invalid)?;
    Ok(format!("{before}{extra}{after}"))
}

/// Copy the project once. Insert a name in each selected unit.
pub(super) fn units(text: &str, paths: &BTreeSet<&str>, pack: &str) -> Option<String> {
    #[derive(Deserialize)]
    struct Units {
        unit: Vec<Spanned<Unit>>,
    }
    #[derive(Deserialize)]
    struct Unit {
        path: Spanned<String>,
        packs: Option<List>,
    }

    let project: Units = toml::from_str(text).ok()?;
    let value = string(pack);
    let mut out = String::with_capacity(text.len());
    let mut offset = 0;
    let mut updated = 0;
    for row in project.unit {
        let row_start = row.span().start;
        let unit = row.into_inner();
        if !paths.contains(unit.path.get_ref().as_str()) {
            continue;
        }
        let (at, extra) = if let Some(list) = unit.packs {
            insertion(text, &list, &value)?
        } else if text.get(row_start..)?.starts_with('{') {
            let at = row_start + 1;
            (at..at, format!(" packs = [{value}], "))
        } else {
            let end = unit.path.span().end;
            let rest = text.get(end..)?;
            match rest.find('\n') {
                Some(index) => {
                    let start = end + index + 1;
                    (start..start, format!("packs = [{value}]\n"))
                }
                None => (text.len()..text.len(), format!("\npacks = [{value}]\n")),
            }
        };
        out.push_str(text.get(offset..at.start)?);
        out.push_str(&extra);
        offset = at.end;
        updated += 1;
    }
    out.push_str(text.get(offset..)?);
    (updated == paths.len()).then_some(out)
}
