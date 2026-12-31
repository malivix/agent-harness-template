//! Named token pairs for checking text contrast without rendering the page.
use serde::Deserialize;
use std::collections::BTreeSet;
use std::path::Path;

/// A foreground and background in one token file.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Contrast {
    /// Public name within the file.
    pub name: String,
    /// Relative path to the sheet or JSON tokens.
    pub file: String,
    /// CSS variable or dotted JSON key.
    pub foreground: String,
    /// CSS variable or dotted JSON key.
    pub background: String,
    /// Use the large-text criterion.
    #[serde(default)]
    pub large: bool,
    /// Require enhanced contrast.
    #[serde(default)]
    pub aaa: bool,
}

impl Contrast {
    pub(super) fn distinct(pairs: &[Self]) -> bool {
        let mut keys = BTreeSet::new();
        pairs
            .iter()
            .all(|pair| keys.insert((&pair.file, &pair.name)))
    }

    pub(crate) fn valid(pairs: &[Self]) -> bool {
        let name = |s: &str| {
            !s.is_empty()
                && s.len() <= 128
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_.$".contains(&b))
        };
        pairs.iter().all(|pair| {
            name(&pair.name)
                && name(&pair.foreground)
                && name(&pair.background)
                && crate::scaffold::lock::is_inside(&pair.file)
                && matches!(
                    Path::new(&pair.file).extension().and_then(|s| s.to_str()),
                    Some("css" | "json")
                )
        })
    }
}
