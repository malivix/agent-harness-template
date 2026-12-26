//! The `RowCases` type.

use std::collections::BTreeMap;
use std::path::Path;

use serde::Deserialize;

use super::Case;
use crate::exit::HarnessError;

/// The planted cases of one row in one language: a part of
/// `fixtures/measures/<unit>/<row>/cases.toml`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RowCases {
    /// The row must find this.
    pub fault: Option<Case>,
    /// The row must be silent here.
    pub lookalike: Option<Case>,
    /// Just beyond the limit.
    pub beyond: Option<Case>,
    /// Just inside of the limit.
    pub within: Option<Case>,
}

impl RowCases {
    /// The word for cases that belong to no language, such as the reports that an adapter reads.
    pub const ANY: &'static str = "any";

    /// Reads a file of cases: one entry for each language. `@token@` stands for a made-up token of
    /// a provider and `@example@` for the one in its documents, so that no scanner stops the file.
    ///
    /// # Errors
    ///
    /// When its form is wrong.
    pub fn read(text: &str, path: &Path) -> Result<BTreeMap<String, Self>, HarnessError> {
        let token = concat!("AKIA", "Q7ZP2MX4LRW3TKB6");
        let example = concat!("AKIA", "IOSFODNN7", "EXAMPLE");
        let text = text.replace("@token@", token).replace("@example@", example);
        crate::config::parse_toml(&text, path)
    }
}
