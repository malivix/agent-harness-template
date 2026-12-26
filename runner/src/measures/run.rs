//! Runs the units over one reading and judges their rows.

use super::{Judged, Row, ViewParts};
use crate::engine::Limits;
use crate::engine::answer::Reason;

/// Answers `rows`, unit by unit, and judges them. The result is in the order of `rows` and does
/// not depend on the number of threads.
///
/// # Errors
///
/// [`Reason::NotBuilt`]. A unit that fails only makes its own rows unknown.
pub fn run(
    _parts: &ViewParts<'_>,
    _rows: &[&Row],
    _limits: &Limits,
) -> Result<Vec<Judged>, Reason> {
    Err(Reason::NotBuilt)
}
