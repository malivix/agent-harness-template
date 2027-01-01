//! `harness/measures.toml`: what a project changes in the catalog.

mod row_setting;
mod settings;

pub use row_setting::RowSetting;
pub use settings::MeasureSettings;

use std::collections::BTreeMap;
use std::path::Path;

use serde::Deserialize;
use toml::Value;

use crate::engine::answer::Claim;
use crate::exit::HarnessError;
use crate::git;
use crate::measures::{Catalog, Level, Row};

/// Its place.
const FILE: &str = "harness/measures.toml";

/// The names of the checks that ran before the engine, with their rows. They stay valid. The view
/// at the end of `verify` reads the same entries.
pub(crate) const OLD_NAMES: &[(&str, Option<&str>)] = &[
    ("fix without a test", Some("fix-without-test")),
    ("new dependency", Some("new-dependency-admission")),
    ("new type escape", Some("type-escapes")),
    ("blanket suppression", Some("suppressed-warnings")),
    ("new copy", Some("new-copies")),
    ("escape in a test", None),
    ("changed lines", Some("change-size")),
];

/// The entry of an old name. Its number counts for the view only: the rows have limits of other
/// kinds.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OldRule {
    level: Level,
    #[serde(rename = "over")]
    _over: usize,
}

/// Reads the file at `root` and at each merge base. Only what every base says counts, so a change
/// cannot loosen its own rules. The file of the change is read to find its faults. Without a base
/// the catalog holds.
///
/// # Errors
///
/// For an unknown row or key, or a level above the one of the catalog.
pub fn load(root: &Path, bases: &[String]) -> Result<MeasureSettings, HarnessError> {
    with_catalog(root, bases, &Catalog::load()?)
}

pub(crate) fn with_catalog(
    root: &Path,
    bases: &[String],
    catalog: &Catalog,
) -> Result<MeasureSettings, HarnessError> {
    let path = root.join(FILE);
    let text = super::present(&path, std::fs::read_to_string(&path))?;
    parse(&text.unwrap_or_default(), &path, catalog)?;
    let mut counted: Option<BTreeMap<String, RowSetting>> = None;
    for base in bases {
        let old = git::show(root, base, FILE)?.unwrap_or_default();
        let at_base = Path::new("harness/measures.toml (at the merge base)");
        let own = parse(&old, at_base, catalog)?;
        counted = Some(match counted {
            None => own,
            Some(mut both) => {
                both.retain(|row, setting| own.get(row) == Some(setting));
                both
            }
        });
    }
    Ok(MeasureSettings {
        rows: counted.unwrap_or_default(),
    })
}

pub(crate) fn parse(
    text: &str,
    path: &Path,
    catalog: &Catalog,
) -> Result<BTreeMap<String, RowSetting>, HarnessError> {
    let wrong = |message: String| HarnessError::Config {
        path: path.to_path_buf(),
        line: None,
        message,
    };
    let entries: BTreeMap<String, Value> = super::parse_toml(text, path)?;
    let (mut rows, mut old) = (BTreeMap::new(), BTreeMap::new());
    for (name, value) in entries {
        let unread = |error: toml::de::Error| wrong(format!("`{name}`: {}", error.message()));
        if let Some((_, row)) = OLD_NAMES.iter().find(|(known, _)| *known == name) {
            let level = value.try_into::<OldRule>().map_err(unread)?.level;
            if let Some(row) = row.and_then(|row| catalog.find(row)) {
                let setting = RowSetting {
                    // It could be above the one of the catalog.
                    level: Some(level.min(row.text.level)),
                    ..RowSetting::default()
                };
                old.insert(row.id.0.to_owned(), setting);
            }
            continue;
        }
        let Some(row) = catalog.find(&name) else {
            return Err(wrong(format!("no measure has the name `{name}`")));
        };
        let setting = value.try_into::<RowSetting>().map_err(unread)?;
        if let Some(fault) = fault_of(&setting, row) {
            return Err(wrong(format!("`{name}`: {fault}")));
        }
        rows.insert(name, setting);
    }
    for (name, setting) in old {
        rows.entry(name).or_insert(setting);
    }
    Ok(rows)
}

fn fault_of(setting: &RowSetting, row: &Row) -> Option<String> {
    if setting.level.is_some_and(|level| level > row.text.level) {
        return Some("the level is above the one of the catalog".to_owned());
    }
    let limit = setting.limit.as_ref()?;
    if row.text.claim != Claim::Value {
        // It would be read and change nothing.
        let place = match row.id.0 {
            "agent-instruction-length" => {
                "; set `max_lines` below `[agents]` in harness/project.toml"
            }
            _ => ", because it reports each finding; `level` and `run` can change",
        };
        return Some(format!("this measure takes no limit here{place}"));
    }
    // The facts and the unit of the row fit to its kind of limit only.
    if limit.kind != row.text.limit.kind {
        return Some("the limit has another kind than in the catalog".to_owned());
    }
    limit.fault().map(str::to_owned)
}

#[cfg(test)]
mod tests;
