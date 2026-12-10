//! `fails-first` (QM-213), retired by ruling R-93. It named new tests that never failed in a run
//! the test-runs hook recorded, and the harness has no hooks. A project's older
//! `harness/gates.toml` may still name the step, so it stays and skips.

use crate::checks::CheckOutput;

/// The reason of every run.
pub const SKIP: &str = "retired: no hook records test runs (ruling R-93); remove this step";

/// Skips.
#[must_use]
pub fn run() -> CheckOutput {
    CheckOutput {
        skipped: Some(SKIP.to_owned()),
        ..CheckOutput::default()
    }
}
