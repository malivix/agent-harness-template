//! What tests of the runner and of the measures run on: a folder with Git, seeded random
//! numbers, and the planted faults of the measures.

mod fixture_report;
mod fixture_result;
mod fixture_state;
#[cfg(test)]
mod folder;
mod measures;
mod planted;
mod random;

pub use fixture_report::FixtureReport;
pub use fixture_result::FixtureResult;
pub use fixture_state::FixtureState;
pub use measures::run_planted;
pub(crate) use planted::planted;
pub use random::Random;

#[cfg(test)]
pub(crate) use folder::{Files, Fixture, files_below, git_command, isolate};
