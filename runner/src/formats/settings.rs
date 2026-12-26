//! Reads files with names and values: TOML, JSON, INI and `.env`.

use super::{FormatFile, Formats};
use crate::engine::Work;
use crate::engine::answer::Reason;

/// Adds the rows of `file` to `Formats::settings`, or nothing with the reason. It never guesses: a form
/// that it does not know is [`Reason::UnknownForm`].
pub(super) fn read(
    _file: &FormatFile<'_>,
    _work: &Work,
    _into: &mut Formats,
) -> Result<(), Reason> {
    Err(Reason::NotBuilt)
}
