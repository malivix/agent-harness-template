//! The earlier of a built-in check's deadline and the tier deadline.

use crate::exit::HarnessError;
use crate::verify::plan::Place;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug)]
pub(crate) struct Deadline {
    pub(crate) start: Instant,
    pub(crate) limit: Duration,
    pub(crate) place: Place,
}

impl Deadline {
    /// Do not start another phase after the limit. Cleanup is unconditional.
    pub(crate) fn check(self) -> Result<(), HarnessError> {
        crate::verify::cancellation::check()?;
        if self.start.elapsed() >= self.limit {
            return Err(HarnessError::Environment {
                what: "check deadline reached".to_owned(),
                install: "inspect the step times before retrying".to_owned(),
            });
        }
        Ok(())
    }
}
