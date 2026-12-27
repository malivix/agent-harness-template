//! Imports that a program can do without: those in a `try` that catches the error, and those that an
//! `if` decides about.

use std::collections::HashSet;

use crate::engine::Notes;
use crate::engine::answer::Reason;
use crate::engine::facts::{FileRecord, FileText, NodeKind};

/// The only kind of note of this unit: the line of such an import.
const OPTIONAL: u16 = 0;

/// Writes down the lines of imports in an `if` or in a `try` with a handler. The handler counts too:
/// what stands there is for the case that something else is missing.
pub(super) fn note(file: &FileText<'_>, notes: &mut Notes<'_>) -> Result<(), Reason> {
    let nodes = &file.tree.nodes;
    // The first token of each part and the one behind it. Nodes come in the order of the text and an
    // outer one before those inside, so the last part is the widest one around what follows.
    let mut parts: Vec<(u32, u32)> = Vec::new();
    // The place behind a node and all below it.
    let behind = |at: usize| Some(at + 1 + nodes.get(at)?.size as usize);
    let kind = |at: usize| nodes.get(at).map(|node| node.kind);
    for (at, node) in nodes.iter().enumerate() {
        let has_handler = || behind(at + 1).and_then(kind) == Some(NodeKind::Handler);
        let is_optional =
            node.kind == NodeKind::If || (node.kind == NodeKind::Try && has_handler());
        if is_optional && parts.last().is_none_or(|(_, end)| *end <= node.token) {
            let next = behind(at).and_then(|next| nodes.get(next));
            parts.push((node.token, next.map_or(u32::MAX, |next| next.token)));
        }
    }
    for import in &file.tree.imports {
        let after = parts.partition_point(|(start, _)| *start <= import.token);
        let around = after.checked_sub(1).and_then(|last| parts.get(last));
        if around.is_some_and(|(_, end)| import.token < *end) {
            let start = file.tokens.start.get(import.token as usize);
            let line = file.tokens.line_of(start.copied().unwrap_or(0));
            notes.add(OPTIONAL, line, None, 0)?;
        }
    }
    Ok(())
}

/// The lines of such imports in one file.
pub(super) fn lines(record: &FileRecord) -> HashSet<u32> {
    let notes = record.notes_of(super::NAME).iter();
    notes.map(|note| note.line).collect()
}
