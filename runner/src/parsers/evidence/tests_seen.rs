//! The `TestsSeen` type of the `evidence` module, in its own file (CODE-13).

use super::{BuildTime, FailedTest};

/// What an output says about its tests.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TestsSeen {
    /// The failed tests in the order found, one that ended its test program first.
    pub failed: Vec<FailedTest>,
    /// The tests that had started and had no result at the end of the output.
    pub open: Vec<String>,
    /// Those of `open` that the runner itself called slow or stopped.
    pub slow: Vec<String>,
    /// How many tests the runner said it has, or how many had a result.
    pub total: Option<u64>,
    /// How many passed, when the output has a line for each.
    pub passed: u64,
    /// How long Cargo compiled.
    pub build: BuildTime,
    /// The lines that belong to a test, for a `pattern` that finds them again.
    pub(crate) read_lines: Vec<String>,
}

impl TestsSeen {
    /// True when nothing is known about a test.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.failed.is_empty() && self.open.is_empty() && self.total.is_none()
    }

    /// Adds `name` to the open tests once.
    pub(super) fn add_open(&mut self, name: String) {
        if !self.open.contains(&name) {
            self.open.push(name);
        }
    }

    /// Adds to the number of tests.
    pub(super) fn add_total(&mut self, number: u64) {
        if number > 0 {
            self.total = Some(self.total.unwrap_or(0).saturating_add(number));
        }
    }
}
