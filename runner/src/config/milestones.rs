//! Reads `harness/milestones.toml`: the acceptance IDs of each milestone, in order, for
//! `cargo xtask accept` (roadmap, "Shared exit checks").
//!
//! The file has a `version` and one `[[milestone]]` table per milestone, each with an `id`
//! such as `M1` and an `accept` list of feature IDs such as `T-01` or `W-06a`. An ID appears in
//! one milestone only, because each feature ID has exactly one home milestone.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::Deserialize;
use toml::Spanned;

mod milestone;
pub use milestone::Milestone;

mod milestones_file;
pub use milestones_file::MilestonesFile;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawFile {
    version: Spanned<u32>,
    #[serde(default)]
    milestone: Vec<RawMilestone>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawMilestone {
    id: Spanned<String>,
    accept: Vec<Spanned<String>>,
}

/// The path of the milestones file under `root`.
fn file_path(root: &Path) -> PathBuf {
    root.join("harness").join("milestones.toml")
}

/// True for `M<digits>`.
fn is_milestone_id(id: &str) -> bool {
    id.strip_prefix('M')
        .is_some_and(|rest| !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit()))
}

/// True for a feature ID: one upper-case letter, `-`, two digits and an optional lower-case
/// letter, as in `T-01` or `W-06a`.
fn is_feature_id(id: &str) -> bool {
    let chars: Vec<char> = id.chars().collect();
    let base = matches!(
        chars.as_slice(),
        [letter, '-', first, second, ..]
            if letter.is_ascii_uppercase() && first.is_ascii_digit() && second.is_ascii_digit()
    );
    let suffix = match chars.get(4..) {
        Some([]) => true,
        Some([letter]) => letter.is_ascii_lowercase(),
        Some(_) | None => false,
    };
    base && suffix
}

fn check_rows(text: &str, raw: RawFile) -> Result<Vec<Milestone>, (Option<u32>, String)> {
    let line = |span: std::ops::Range<usize>| super::line_at(text, span.start);
    if *raw.version.get_ref() != 1 {
        return Err((line(raw.version.span()), "`version` must be 1".to_owned()));
    }
    let mut seen_milestones = BTreeSet::new();
    let mut homes: BTreeMap<String, String> = BTreeMap::new();
    let mut milestones = Vec::new();
    for row in raw.milestone {
        let id_line = line(row.id.span());
        let id = row.id.into_inner();
        if !is_milestone_id(&id) {
            return Err((
                id_line,
                format!("`{id}` is not a milestone ID; write it as M1"),
            ));
        }
        if !seen_milestones.insert(id.clone()) {
            return Err((id_line, format!("milestone `{id}` appears twice; keep one")));
        }
        let mut accept = Vec::new();
        for entry in row.accept {
            let entry_line = line(entry.span());
            let feature = entry.into_inner();
            if !is_feature_id(&feature) {
                return Err((
                    entry_line,
                    format!("`{feature}` is not a feature ID; write it as T-01"),
                ));
            }
            if let Some(home) = homes.get(&feature) {
                return Err((
                    entry_line,
                    format!("`{feature}` is in {home} and {id}; each ID has one home milestone"),
                ));
            }
            homes.insert(feature.clone(), id.clone());
            accept.push(feature);
        }
        milestones.push(Milestone { id, accept });
    }
    Ok(milestones)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exit::HarnessError;

    fn parse(text: &str) -> Result<MilestonesFile, HarnessError> {
        MilestonesFile::parse(text, Path::new("harness/milestones.toml"))
    }

    #[test]
    fn loads_six_milestones_in_order() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/roundtrip");
        let file = MilestonesFile::load(&root).unwrap();
        let ids: Vec<&str> = file.milestones.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, ["M0", "M1", "M2", "M3", "M4", "M5"]);
        assert_eq!(file.milestones[0].accept, Vec::<String>::new());
        assert_eq!(file.milestones[1].accept[0], "T-01");
        assert!(file.milestones[1].accept.contains(&"W-06a".to_owned()));
        assert_eq!(file.milestones[5].accept, ["N-02", "N-05"]);
    }

    #[test]
    fn rejects_duplicate_acceptance_id() {
        let text = "version = 1\n[[milestone]]\nid = \"M1\"\naccept = [\"T-01\"]\n\
                    [[milestone]]\nid = \"M2\"\naccept = [\"T-02\", \"T-01\"]\n";
        match parse(text) {
            Err(HarnessError::Config { line, message, .. }) => {
                assert_eq!(line, Some(7));
                assert_eq!(
                    message,
                    "`T-01` is in M1 and M2; each ID has one home milestone"
                );
            }
            other => panic!("expected a config error, got {other:?}"),
        }
    }

    #[test]
    fn rejects_unknown_key() {
        let text = "version = 1\n[[milestone]]\nid = \"M1\"\naccept = []\nexit = []\n";
        match parse(text) {
            Err(HarnessError::Config { line, message, .. }) => {
                assert_eq!(line, Some(5));
                assert!(message.contains("unknown field `exit`"), "{message}");
            }
            other => panic!("expected a config error, got {other:?}"),
        }
    }

    #[test]
    fn rejects_bad_acceptance_id() {
        let text = "version = 1\n[[milestone]]\nid = \"M1\"\naccept = [\"t01\"]\n";
        match parse(text) {
            Err(HarnessError::Config { line, message, .. }) => {
                assert_eq!(line, Some(4));
                assert_eq!(message, "`t01` is not a feature ID; write it as T-01");
            }
            other => panic!("expected a config error, got {other:?}"),
        }
    }

    #[test]
    fn up_to_stops_at_named_milestone() {
        let text = "version = 1\n[[milestone]]\nid = \"M0\"\naccept = []\n\
                    [[milestone]]\nid = \"M1\"\naccept = [\"T-01\"]\n\
                    [[milestone]]\nid = \"M2\"\naccept = [\"T-10\"]\n";
        let file = parse(text).unwrap();
        let ids: Vec<&str> = file
            .up_to("M1")
            .unwrap()
            .iter()
            .map(|m| m.id.as_str())
            .collect();
        assert_eq!(ids, ["M0", "M1"]);
        assert_eq!(file.up_to("M9"), None);
    }
}
