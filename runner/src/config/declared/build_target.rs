//! Build options belong to one target of one project.
use serde::Deserialize;
use std::collections::BTreeSet;

/// A target with its permitted options. No command comes from a declaration.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BuildTarget {
    /// Repository-relative Cargo.toml, go.mod or package.json.
    pub manifest: String,
    /// Compiler target.
    pub target: String,
    /// Individual options allowed for this target.
    #[serde(default)]
    pub options: Vec<String>,
}

fn part(s: &str) -> bool {
    !s.starts_with('-')
        && !matches!(s, "" | "." | "..")
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._+-".contains(&b))
}

impl BuildTarget {
    pub(crate) fn compiler(&self) -> Option<&'static str> {
        match self.manifest.rsplit('/').next()? {
            "Cargo.toml" => Some("rustc"),
            "go.mod" => Some("go"),
            "package.json" => Some("tsc"),
            _ => None,
        }
    }

    pub(crate) fn key(&self) -> Option<String> {
        if self.manifest.len() > 512
            || !self.manifest.split('/').all(part)
            || !part(&self.target)
            || self.target.len() > 128
            || self.options.len() > 64
            || !self.options.iter().all(|s| part(s) && s.len() <= 128)
        {
            return None;
        }
        self.compiler()?;
        let options: BTreeSet<_> = self.options.iter().map(String::as_str).collect();
        if options.len() != self.options.len() {
            return None;
        }
        let key = format!(
            "{}@{}[{}]",
            self.manifest,
            self.target,
            options.into_iter().collect::<Vec<_>>().join(",")
        );
        (key.len() <= 1024).then_some(key)
    }
}
