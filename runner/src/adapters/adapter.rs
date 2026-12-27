//! The `Adapter` trait.

use std::fmt;

use super::{Evidence, Request, Room};
use crate::exit::HarnessError;

/// A built-in adapter. It has no method for probes: the runner puts them into the request, and
/// the adapter treats their folders like the project.
pub trait Adapter: Sync + fmt::Debug {
    /// Its name: that of its unit.
    fn name(&self) -> &'static str;

    /// True when it answers from reports, which its step then has to name.
    fn reads_reports(&self) -> bool {
        false
    }

    /// Looks at the items of `request`. All that it starts and writes belongs into `room`.
    ///
    /// # Errors
    ///
    /// When it cannot answer, for example because a tool is missing. All its rows are unknown
    /// then.
    fn run(&self, request: &Request, room: &Room) -> Result<Evidence, HarnessError>;
}
