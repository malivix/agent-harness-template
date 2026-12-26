//! The `NotBuiltAdapter` type.

use super::{Adapter, Evidence, Request, Room};
use crate::exit::HarnessError;

/// The place of an adapter that is planned.
#[derive(Clone, Copy, Debug)]
pub struct NotBuiltAdapter(pub &'static str);

impl Adapter for NotBuiltAdapter {
    fn name(&self) -> &'static str {
        self.0
    }

    fn run(&self, _request: &Request, _room: &Room) -> Result<Evidence, HarnessError> {
        Err(HarnessError::not_built(&format!("the adapter {}", self.0)))
    }
}
