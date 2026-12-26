//! Probes: does the adapter see a fault that is there, and is it silent when there is none?

use super::{Evidence, PlacedProbe, Room};
use crate::exit::HarnessError;
use crate::measures::MeasureId;

/// Puts the fault and the look-alike of each row into two folders of `room` with random names.
///
/// # Errors
///
/// When a row has no fixture or a folder cannot be written.
pub fn place_probes(_rows: &[MeasureId], _room: &Room) -> Result<Vec<PlacedProbe>, HarnessError> {
    Err(HarnessError::not_built("the probes of adapters"))
}

/// The rows whose fault was not seen or whose look-alike was reported. They are unknown with
/// [`Reason::ProbeFailed`](crate::engine::answer::Reason::ProbeFailed).
///
/// # Errors
///
/// While it is not built. No row may pass by that.
pub fn failed_rows(
    _placed: &[PlacedProbe],
    _evidence: &Evidence,
) -> Result<Vec<String>, HarnessError> {
    Err(HarnessError::not_built("the check of probes"))
}
