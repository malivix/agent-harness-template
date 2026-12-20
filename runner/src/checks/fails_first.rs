//! `fails-first` (QM-213), retired by ruling R-93. It named new tests that never failed in a run
//! the test-runs hook recorded, and the harness has no hooks. A project's older
//! `harness/gates.toml` may still name the step, so it stays and skips.

use crate::checks::CheckOutput;

/// The reason of every run.
pub const SKIP: &str = "retired step, no result (ruling R-93); leave it, the owner removes it";

/// Skips.
#[must_use]
pub fn run() -> CheckOutput {
    CheckOutput {
        skipped: Some(SKIP.to_owned()),
        ..CheckOutput::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_retired_step_tells_the_agent_to_leave_it() {
        let output = run();
        assert_eq!(
            output.skipped.as_deref(),
            Some("retired step, no result (ruling R-93); leave it, the owner removes it")
        );
    }
}
