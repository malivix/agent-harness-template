//! The `MutantReport` type: the file `mutants.json` in the folder of a run.

use std::path::Path;

use serde::{Deserialize, Serialize};

use super::{BothSides, Mutant, ReportScope};
use crate::engine::answer::Reason;
use crate::exit::HarnessError;

/// The largest report that is read.
const BYTES: u64 = 64 << 20;

/// All that a run of the mutants found out.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MutantReport {
    /// The form of the file. A reader takes only [`MutantReport::FORMAT`].
    pub format: u32,
    /// The Git tree of the commit that was checked out, or empty.
    pub tree: String,
    /// Which lines the mutants stand on.
    pub scope: ReportScope,
    /// How many tests ran on the code as it is.
    pub tests_asked: u32,
    /// How many tests there are.
    pub tests_all: u32,
    /// More tests are there that could not be built in time.
    #[serde(default)]
    pub tests_left_out: bool,
    /// Parts of the tests that do not load, so nobody could ask them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tests_unloaded: Vec<String>,
    /// How many places were left out because there were too many.
    #[serde(default)]
    pub above_limit: u32,
    /// Tests that fail on the code as it is, so they said nothing.
    #[serde(default)]
    pub tests_failing: Vec<String>,
    /// The change only adds code, so no old test can know it.
    #[serde(default)]
    pub is_all_new: bool,
    /// For how many survivors the compiler was asked whether they are the same program. `None` when
    /// it was not asked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compared: Option<u32>,
    /// Mutants of unchanged lines in changed files, tried before and after the change.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub both_sides: Vec<BothSides>,
    /// Languages with changed lines that were not tried, each with the reason.
    #[serde(default)]
    pub left_out: Vec<(String, String)>,
    /// The mutants, by path and line.
    pub mutants: Vec<Mutant>,
}

impl MutantReport {
    /// The form that this runner writes.
    pub const FORMAT: u32 = 1;

    /// The name of the file.
    pub const FILE: &'static str = "mutants.json";

    /// A report without a mutant.
    #[must_use]
    pub fn new(tree: String, scope: ReportScope) -> Self {
        Self {
            format: Self::FORMAT,
            tree,
            scope,
            tests_asked: 0,
            tests_all: 0,
            tests_left_out: false,
            tests_unloaded: Vec::new(),
            above_limit: 0,
            tests_failing: Vec::new(),
            is_all_new: false,
            compared: None,
            both_sides: Vec::new(),
            left_out: Vec::new(),
            mutants: Vec::new(),
        }
    }

    /// True when each test of the project was asked. Else a change that no test noticed is unknown,
    /// and a share of the noticed ones would be too high.
    #[must_use]
    pub fn asked_all(&self) -> bool {
        self.tests_asked >= self.tests_all && !self.tests_left_out && self.tests_unloaded.is_empty()
    }

    /// Writes the report to `path`.
    ///
    /// # Errors
    ///
    /// When the file cannot be written.
    pub fn write(&self, path: &Path) -> Result<(), HarnessError> {
        let text = serde_json::to_vec_pretty(self).map_err(std::io::Error::other);
        let done = text.and_then(|text| std::fs::write(path, text));
        done.map_err(|error| HarnessError::Environment {
            what: format!("cannot write {}: {error}", path.display()),
            install: "free some space".to_owned(),
        })
    }

    /// Reads the report at `path`.
    ///
    /// # Errors
    ///
    /// [`Reason::ToolAbsent`] when there is none, [`Reason::TooLarge`] above 64 MiB, and
    /// the reasons of [`MutantReport::parse`].
    pub fn read(path: &Path) -> Result<Self, Reason> {
        let meta = path.metadata().map_err(|_error| Reason::ToolAbsent)?;
        if meta.len() > BYTES {
            return Err(Reason::TooLarge);
        }
        let text = std::fs::read(path).map_err(|_error| Reason::Unreadable)?;
        Self::parse(&text)
    }

    /// Reads the text of a report.
    ///
    /// # Errors
    ///
    /// [`Reason::ReportCut`] for one that ends too early, and [`Reason::UnknownForm`] for another
    /// form.
    pub fn parse(text: &[u8]) -> Result<Self, Reason> {
        let found: Self = serde_json::from_slice(text).map_err(|error| {
            if error.is_eof() {
                Reason::ReportCut
            } else {
                Reason::UnknownForm
            }
        })?;
        if found.format == Self::FORMAT {
            Ok(found)
        } else {
            Err(Reason::UnknownForm)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::Fixture;
    use crate::mutants::{MutantKind, MutantState};

    /// Another unit reads this file, so its words stay.
    #[test]
    fn the_file_has_the_agreed_words() {
        let text = r#"{
            "format": 1, "tree": "", "scope": "change", "tests_asked": 2, "tests_all": 3,
            "mutants": [{
                "id": 7, "path": "src/a.rs", "line": 3, "kind": "left_out_call", "function": "f",
                "was": "g()", "now": "", "state": "not_tried", "reached_by": ["a"],
                "noticed_by": [], "new_tests_only": false
            }]
        }"#;
        let fixture = Fixture::new("mutants_report_words");
        fixture.write("one.json", text);
        fixture.write("cut.json", &text[..60]);
        fixture.write(
            "later.json",
            &text.replace("\"format\": 1", "\"format\": 2"),
        );
        let read = |name: &str| MutantReport::read(&fixture.root().join(name));
        let report = read("one.json").unwrap();
        let [own] = &report.mutants[..] else {
            panic!("one mutant")
        };
        assert_eq!(own.kind, MutantKind::LeftOutCall);
        assert_eq!(own.state, MutantState::NotTried);
        assert_eq!((report.tests_asked, report.tests_all), (2, 3));
        assert_eq!(read("cut.json"), Err(Reason::ReportCut));
        assert_eq!(read("later.json"), Err(Reason::UnknownForm));
        assert_eq!(read("none.json"), Err(Reason::ToolAbsent));
    }
}
