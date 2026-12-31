//! A message family and its earlier releases, oldest first.
use super::BuildInput;
use serde::Deserialize;
use std::collections::BTreeSet;

/// Direction and duration of the promised compatibility.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum Compatibility {
    /// New readers understand the previous release.
    Backward,
    /// Old readers understand the new release.
    Forward,
    /// Both directions for the two releases.
    Full,
    /// Later readers understand all earlier releases.
    BackwardTransitive,
    /// Earlier readers understand all later releases.
    ForwardTransitive,
    /// Both directions among all releases.
    FullTransitive,
}

/// The merge base supplies the previous version and any retained snapshots.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Message {
    /// Local stable family name.
    pub name: String,
    /// The schema that changes.
    pub path: String,
    /// Which direction a reader must support.
    pub level: Compatibility,
    /// Earlier snapshots, excluding the previous version at path.
    #[serde(default)]
    pub retained: Vec<String>,
    /// Persistent messages always need the transitive comparison.
    #[serde(default)]
    pub stored: bool,
}

impl Message {
    pub(super) fn valid(entries: &[Self]) -> bool {
        let mut names = BTreeSet::new();
        let mut paths = BTreeSet::new();
        entries.iter().all(|rule| {
            let Some(suffix) = [".avsc", ".proto", ".schema.json"]
                .into_iter()
                .find(|suffix| rule.path.ends_with(suffix))
            else {
                return false;
            };
            let mut versions = BTreeSet::from([&rule.path]);
            BuildInput::valid_step(&rule.name)
                && names.insert(&rule.name)
                && BuildInput::path(&rule.path)
                && paths.insert(&rule.path)
                && rule.retained.iter().all(|path| {
                    BuildInput::path(path) && path.ends_with(suffix) && versions.insert(path)
                })
        })
    }
}
