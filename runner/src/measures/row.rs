//! The `Row` type.

use super::{Level, MeasureId, Proof, RowText, UNITS, UnitName};
use crate::engine::answer::LooksAt;
use crate::engine::facts::{FactGroup, FactSet, SourceLanguage};

/// A row of the catalog.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    /// Its name.
    pub id: MeasureId,
    /// The unit that answers it.
    pub unit: UnitName,
    /// Its facts as a set.
    pub facts: FactSet,
    /// What the catalog file says.
    pub text: RowText,
    /// What was shown so far.
    pub proof: Option<Proof>,
}

impl Row {
    /// The level that counts: the lower one of catalog and proof. Without a proof a row is weak.
    ///
    /// A row on links that reads Rust stays weak with any proof. Experiment X3 failed for the uses
    /// of a name there, and the owner has not decided on its calls. A row has one level for all of
    /// its languages.
    #[must_use]
    pub fn level(&self) -> Level {
        if self.text.off {
            return Level::Off;
        }
        if self.starts_as_today() {
            return self.text.level;
        }
        let mut languages = self.text.languages.iter();
        let is_rust = languages.any(|own| matches!(own.as_str(), "rust" | "any"));
        if is_rust && self.facts.has(FactGroup::Links) {
            return self.text.level.min(Level::Weak);
        }
        let shown = self.proof.as_ref().map_or(Level::Weak, |proof| proof.level);
        self.text.level.min(shown)
    }

    /// True when it looks at code in `language`.
    #[must_use]
    pub fn reads(&self, language: SourceLanguage) -> bool {
        let name = match language {
            SourceLanguage::Rust => "rust",
            SourceLanguage::Python => "python",
            SourceLanguage::Go => "go",
            SourceLanguage::TypeScript | SourceLanguage::Script | SourceLanguage::JavaScript => {
                "typescript"
            }
        };
        let mut own = self.text.languages.iter();
        own.any(|own| own == name || own == "any")
    }

    /// False when it is only planned.
    #[must_use]
    pub fn is_built(&self) -> bool {
        let mut units = UNITS.iter().map(|entry| entry.unit);
        units.any(|unit| unit.name() == self.unit && unit.builds(self.id))
    }

    /// Where a finding can be seen, for `judge`. A row without the base looks at the head.
    #[must_use]
    pub fn looks_at(&self) -> LooksAt {
        if self.facts.has(FactGroup::Base) {
            self.text.looks_at.unwrap_or(LooksAt::Both)
        } else {
            LooksAt::Head
        }
    }

    /// True for a check that ran before the engine.
    #[must_use]
    pub fn starts_as_today(&self) -> bool {
        self.text.starts.is_some()
    }
}
