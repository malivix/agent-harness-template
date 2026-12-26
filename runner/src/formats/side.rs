//! Reads the formats of one side.

use std::str;

use super::{FormatFile, FormatKind, Formats};
use crate::engine::answer::{Gap, Reason};
use crate::engine::facts::{SideSet, SourceFile, SourceSet};
use crate::engine::{ByteSource, Work};

/// Reads every file of `set` on `side` that has a reader here. A file that cannot be read is a
/// gap, and the others still count.
#[must_use]
pub fn read_side(set: &SourceSet, side: SideSet, bytes: &dyn ByteSource, work: &Work) -> Formats {
    let mut formats = Formats::default();
    let mut buffer = Vec::new();
    let files = set.files.iter().filter(|file| file.side.has(side));
    for file in files.filter(|file| FormatKind::of(&file.path).is_some()) {
        if let Err(reason) = add(&mut formats, file, bytes, &mut buffer, work) {
            formats.gaps.push(Gap::file(&file.path, reason));
        }
    }
    formats
}

fn add(
    formats: &mut Formats,
    file: &SourceFile,
    bytes: &dyn ByteSource,
    buffer: &mut Vec<u8>,
    work: &Work,
) -> Result<(), Reason> {
    // After the end of the work no file is fetched any more.
    if let Some(reason) = work.stopped() {
        return Err(reason);
    }
    bytes.read(file, buffer)?;
    let text = str::from_utf8(buffer).map_err(|_error| Reason::NotText)?;
    let path = &file.path;
    formats.read(&FormatFile { path, text }, work);
    Ok(())
}

#[cfg(test)]
mod tests;
