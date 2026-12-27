//! The `RowCases` type.

use std::collections::BTreeMap;
use std::path::Path;

use serde::Deserialize;

use super::Case;
use super::made_files::write_out;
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
    /// A path with `@01..29@` stands for 29 files, in whose text `@n@` is the own number and
    /// `@n+1@` the next one. A line with `@01..29@` stands for 29 lines.
    ///
    /// # Errors
    ///
    /// When its form is wrong, when one side of a case has a file twice, or when the name of a file
    /// leads out of the folder of the case.
    pub fn read(text: &str, path: &Path) -> Result<BTreeMap<String, Self>, HarnessError> {
        let token = concat!("AKIA", "Q7ZP2MX4LRW3TKB6");
        let example = concat!("AKIA", "IOSFODNN7", "EXAMPLE");
        let text = text.replace("@token@", token).replace("@example@", example);
        let mut languages: BTreeMap<String, Self> = crate::config::parse_toml(&text, path)?;
        for cases in languages.values_mut() {
            for case in cases.all_mut() {
                let fault = |message| HarnessError::Config {
                    path: path.to_path_buf(),
                    line: None,
                    message,
                };
                write_out(case)
                    .map_err(|twice| fault(format!("the file `{twice}` stands there twice")))?;
                if let Some(name) = case.outside() {
                    return Err(fault(format!("`{name}` is no path inside the case")));
                }
            }
        }
        Ok(languages)
    }

    fn all_mut(&mut self) -> impl Iterator<Item = &mut Case> {
        let all = [
            &mut self.fault,
            &mut self.lookalike,
            &mut self.beyond,
            &mut self.within,
        ];
        all.into_iter().flatten()
    }
}
