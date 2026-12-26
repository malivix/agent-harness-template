//! Reads Markdown and plain text.

mod inline;
mod markdown;

use std::sync::Arc;

use super::{Document, FormatFile, Formats, Paragraph};
use crate::engine::Work;
use crate::engine::answer::{LineRange, Reason};

/// Adds the rows of `file` to `Formats::documents`, or nothing with the reason. It never guesses: a form
/// that it does not know is [`Reason::UnknownForm`].
///
/// Code inside a line keeps its backticks in the text, so that a reader of words can leave it out
/// and a reader of names can find it. reStructuredText has no reader yet.
pub(super) fn read(file: &FormatFile<'_>, work: &Work, into: &mut Formats) -> Result<(), Reason> {
    let mut document = Document {
        path: Arc::clone(file.path),
        headings: Vec::new(),
        links: Vec::new(),
        code: Vec::new(),
        paragraphs: Vec::new(),
    };
    let text = file.text.strip_prefix('\u{feff}').unwrap_or(file.text);
    match file.path.extension().and_then(|ending| ending.to_str()) {
        Some("md" | "markdown") => markdown::read(text, work, &mut document)?,
        Some("txt") => document.paragraphs = plain(text),
        _ => return Err(Reason::NotBuilt),
    }
    into.documents.push(document);
    Ok(())
}

/// The parts between empty lines.
fn plain(text: &str) -> Vec<Paragraph> {
    let mut found: Vec<Paragraph> = Vec::new();
    let mut is_open = false;
    for (line, own) in (1_u32..).zip(text.lines()) {
        let own = own.trim();
        let open = found.last_mut().filter(|_| is_open);
        is_open = !own.is_empty();
        match open {
            _ if own.is_empty() => {}
            Some(open) => {
                open.text.push(' ');
                open.text.push_str(own);
                open.lines.last = line;
            }
            None => found.push(Paragraph {
                text: own.to_owned(),
                lines: LineRange::one(line),
            }),
        }
    }
    found
}

#[cfg(test)]
mod tests;
