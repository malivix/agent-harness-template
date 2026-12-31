//! An environment names a public example, never a deployment's live settings.
use serde::Deserialize;
use std::collections::BTreeSet;
use std::path::Path;

/// One named environment and its public settings example.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Environment {
    /// Short name shown in a report.
    pub name: String,
    /// Path of its public example in the repository.
    pub file: String,
}

impl Environment {
    pub(crate) fn valid(list: &[Self]) -> bool {
        let mut names = BTreeSet::new();
        let mut files = BTreeSet::new();
        list.iter().all(|env| {
            !env.name.is_empty()
                && env.name.len() <= 128
                && env
                    .name
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"_-.".contains(&c))
                && names.insert(&env.name)
                && files.insert(Path::new(&env.file))
                && crate::scaffold::lock::is_inside(&env.file)
                && Path::new(&env.file)
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(example)
        })
    }
}
fn example(name: &str) -> bool {
    let Some((stem, ext)) = name.rsplit_once('.') else {
        return false;
    };
    if name.starts_with(".env.") {
        return matches!(ext, "example" | "sample" | "template");
    }
    matches!(
        ext,
        "toml" | "json" | "yaml" | "yml" | "ini" | "cfg" | "properties" | "env"
    ) && matches!(
        stem.rsplit('.').next(),
        Some("example" | "sample" | "template")
    )
}
