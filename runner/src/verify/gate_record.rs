//! The `GateRecord` type of the `verify` module, in its own file (CODE-13).

use std::io::ErrorKind;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::exit::HarnessError;
use crate::verify::plan::Selection;

/// The record file in a run folder.
pub const FILE: &str = "gate.json";

/// What one `verify` run found, written to `gate.json` in its run folder. `evidence` reads
/// it to build `gate.txt` and to check that the run is for the head commit (DONE-04).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GateRecord {
    /// The tier: `fast`, `full` or `scheduled`.
    pub tier: String,
    /// The head commit when the run started, or `None` before the first commit.
    pub head: Option<String>,
    /// True when the tree had no uncommitted change when the run started. A run on a dirty
    /// tree checked files that the head commit may not hold, so it proves nothing for it.
    pub clean: bool,
    /// The exit code of the run.
    pub code: u8,
    /// Every step row, then the summary line. A passing run prints only the summary line,
    /// but this record keeps every row.
    pub lines: Vec<String>,
    /// The `--step` IDs of the run. A run limited to some steps is not a whole tier.
    pub steps: Vec<String>,
    /// The `--skip` IDs of the run: another job runs them, so the run is not a whole tier.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skip: Vec<String>,
    /// `k/n` for a `--shard` run, which ran only its part of each sharded step.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shard: Option<String>,
    /// True for a `--staged` run, which reads the staged files only.
    pub staged: bool,
    /// `pre-commit` for a `--pre-commit` run, which ran only the checks and the marked steps;
    /// left out for the whole tier.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selection: Option<Selection>,
    /// Set when the verdict is advisory, such as `advisory: no VCS` for a checkout with no
    /// version control, whose history checks were skipped.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub advisory: Option<String>,
}

fn environment(what: String) -> HarnessError {
    HarnessError::Environment {
        what,
        install: "run cargo xtask verify full again".to_owned(),
    }
}

impl GateRecord {
    /// True when the run covered only part of its tier: `--step`, `--skip`, `--shard` or
    /// `--pre-commit`.
    #[must_use]
    pub fn partial(&self) -> bool {
        !self.steps.is_empty()
            || !self.skip.is_empty()
            || self.shard.is_some()
            || self.selection.is_some()
    }

    /// Writes the record to `gate.json` in `run_dir`.
    ///
    /// # Errors
    ///
    /// Returns [`HarnessError::Environment`] when the file cannot be written.
    pub fn write(&self, run_dir: &Path) -> Result<(), HarnessError> {
        self.write_after(run_dir, || Ok(()))
    }

    /// Sync the gate in private. Publish the completion marker only when
    /// the associated snapshot is in place.
    pub(crate) fn write_after(
        &self,
        run_dir: &Path,
        before_publish: impl FnOnce() -> Result<(), HarnessError>,
    ) -> Result<(), HarnessError> {
        let path = run_dir.join(FILE);
        // The lines name the project's runner, as the printed output does (`[project] runner`).
        let mut record = self.clone();
        for line in &mut record.lines {
            *line = crate::runner_name::rename(line).into_owned();
        }
        crate::swap::replace_json_after(
            &path,
            "check the verification folder and retry",
            &record,
            || {
                super::cancellation::check()?;
                before_publish()?;
                // If staging a snapshot lost the caller, keep the pending
                // marker so the next run checks those inputs again.
                super::cancellation::check()
            },
        )
    }

    /// Reads the record of `run_dir`, or `None` when the run wrote none.
    ///
    /// # Errors
    ///
    /// Returns [`HarnessError::Environment`] when the file cannot be read or is not a record.
    pub fn read(run_dir: &Path) -> Result<Option<Self>, HarnessError> {
        let path = run_dir.join(FILE);
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
            Err(error) => {
                return Err(environment(format!(
                    "cannot read {}: {error}",
                    path.display()
                )));
            }
        };
        serde_json::from_str(&text).map(Some).map_err(|error| {
            environment(format!("{} is not a gate record: {error}", path.display()))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::Fixture;

    fn record() -> GateRecord {
        GateRecord {
            tier: "full".to_owned(),
            head: Some("a".repeat(40)),
            clean: true,
            code: 0,
            lines: vec![
                "PASS      fmt: ok".to_owned(),
                "1 passed, 0 failed, 0 unknown, 0 deferred, 0 skipped. Logs: x".to_owned(),
            ],
            steps: Vec::new(),
            skip: Vec::new(),
            shard: None,
            staged: false,
            selection: None,
            advisory: None,
        }
    }

    #[test]
    fn gate_record_round_trips_through_run_folder() {
        let fixture = Fixture::new("gate_record_round_trips_through_run_folder");
        record().write(fixture.root()).unwrap();
        assert!(fixture.root().join(FILE).is_file());
        assert_eq!(GateRecord::read(fixture.root()).unwrap(), Some(record()));
    }

    #[test]
    fn a_reader_of_the_previous_gate_keeps_the_complete_record() {
        let fixture = Fixture::new("gate_publication");
        let root = fixture.root();
        record().write(root).unwrap();
        let before = std::fs::read(root.join(FILE)).unwrap();
        std::fs::hard_link(root.join(FILE), root.join("previous")).unwrap();
        let mut next = record();
        next.code = 1;
        next.lines = vec!["FAIL      fmt: one failure".to_owned()];
        next.write(root).unwrap();
        assert_eq!(std::fs::read(root.join("previous")).unwrap(), before);
        assert_eq!(GateRecord::read(root).unwrap(), Some(next));
    }

    #[test]
    fn missing_gate_record_reads_none() {
        let fixture = Fixture::new("missing_gate_record_reads_none");
        assert_eq!(GateRecord::read(fixture.root()).unwrap(), None);
    }

    #[test]
    fn record_without_limits_is_not_a_record() {
        let fixture = Fixture::new("record_without_limits_is_not_a_record");
        fixture.write(
            FILE,
            "{\"tier\":\"full\",\"head\":null,\"clean\":true,\"code\":0,\"lines\":[]}\n",
        );
        let error = GateRecord::read(fixture.root()).unwrap_err();
        let HarnessError::Environment { what, .. } = &error else {
            panic!("expected an environment error, got {error:?}");
        };
        assert!(what.contains("missing field `steps`"), "{what}");
    }

    #[test]
    fn bad_gate_record_is_environment() {
        let fixture = Fixture::new("bad_gate_record_is_environment");
        fixture.write(FILE, "not json\n");
        let error = GateRecord::read(fixture.root()).unwrap_err();
        let HarnessError::Environment { what, install } = &error else {
            panic!("expected an environment error, got {error:?}");
        };
        assert!(what.contains("is not a gate record"), "{what}");
        assert_eq!(install, "run cargo xtask verify full again");
    }
}
