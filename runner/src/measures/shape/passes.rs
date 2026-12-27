//! The parts of a function that do nothing but pass on an error.
//!
//! - Go: an `if` with nothing but `err != nil` and nothing but a `return` that names the error.
//! - Python, TypeScript and JavaScript: a handler that only throws.
//!
//! Rust writes `?`, which is no branch. Everything else counts, because an extra branch that is
//! left out would hide a long or branched function.

use std::collections::{BTreeMap, HashMap};

use crate::engine::answer::Reason;
use crate::engine::facts::{
    FileText, Node, NodeKind, RowRef, SourceLanguage, TokenKind, TokenSpan, Tokens,
};
use crate::engine::{Notes, Project};
use crate::measures::UnitName;

/// Writes one note for each function with such parts: its row in the place of the line, and the sum
/// of `worth` over them.
pub(in crate::measures) fn note(
    file: &FileText<'_>,
    notes: &mut Notes<'_>,
    worth: fn(&FileText<'_>, TokenSpan) -> u32,
) -> Result<(), Reason> {
    if file.language == SourceLanguage::Rust {
        return Ok(());
    }
    let nodes = &file.tree.nodes;
    let rows = (0..).zip(&file.tree.functions);
    let rows: HashMap<u32, u32> = rows.map(|(row, own)| (own.node.0, row)).collect();
    let mut sums: BTreeMap<u32, u32> = BTreeMap::new();
    let mut open: Vec<(usize, u32)> = Vec::new();
    for (number, (at, node)) in (0..).zip(nodes.iter().enumerate()) {
        while open.pop_if(|(end, _)| *end <= at).is_some() {}
        if node.kind == NodeKind::Function
            && let Some(row) = rows.get(&number)
        {
            open.push((end_of(nodes, at), *row));
        }
        if let Some((_, row)) = open.last()
            && let Some(span) = part_at(file, at)
        {
            let sum = sums.entry(*row).or_default();
            *sum = sum.saturating_add(worth(file, span));
        }
    }
    for (row, sum) in sums {
        notes.add(0, row, None, i64::from(sum))?;
    }
    Ok(())
}

/// What [`note`] wrote for `unit`, by function.
pub(in crate::measures) fn noted(project: &Project, unit: UnitName) -> HashMap<RowRef, u64> {
    let mut found = HashMap::new();
    for record in project.records() {
        for own in record.notes_of(unit) {
            let place = RowRef {
                file: record.file,
                row: own.line,
            };
            found.insert(place, u64::try_from(own.value).unwrap_or(0));
        }
    }
    found
}

/// The lines that hold only tokens of `span`.
pub(in crate::measures) fn own_lines(file: &FileText<'_>, span: TokenSpan) -> u32 {
    let tokens = file.tokens;
    let lines = |token: u32| {
        let at = token as usize;
        let (start, end) = (*tokens.start.get(at)?, *tokens.end.get(at)?);
        let is_real = end > start && tokens.kind.get(at) != Some(&TokenKind::LineEnd);
        is_real.then(|| (tokens.line_of(start), tokens.line_of(end - 1)))
    };
    let count = u32::try_from(tokens.kind.len()).unwrap_or(u32::MAX);
    let before = (0..span.first).rev().find_map(lines);
    let after = (span.last.saturating_add(1)..count).find_map(lines);
    // A line that another part of the function has too is not theirs.
    let mut last = before.map_or(0, |(_, last)| last);
    let limit = after.map_or(u32::MAX, |(first, _)| first);
    let mut sum = 0;
    for (from, to) in (span.first..=span.last).filter_map(lines) {
        let (from, to) = (from.max(last.saturating_add(1)), to.min(limit - 1));
        sum += to.saturating_add(1).saturating_sub(from);
        last = last.max(to);
    }
    sum
}

fn end_of(nodes: &[Node], at: usize) -> usize {
    nodes.get(at).map_or(at, |node| at + 1 + node.size as usize)
}

/// The tokens of the part that starts at this node, when it only passes on an error. What stands
/// before the test of an `if` in Go is work and stays.
fn part_at(file: &FileText<'_>, at: usize) -> Option<TokenSpan> {
    let node = file.tree.nodes.get(at)?;
    if node.kind == NodeKind::If && file.language == SourceLanguage::Go {
        return error_test(file, at);
    }
    if node.kind != NodeKind::Handler {
        return None;
    }
    let nodes = &file.tree.nodes;
    let next = nodes.get(at + 1)?;
    let block = if next.kind == NodeKind::Condition {
        end_of(nodes, at + 1)
    } else {
        at + 1
    };
    let last = only(file, block, end_of(nodes, at), NodeKind::Throw)?;
    Some(TokenSpan {
        first: node.token,
        last,
    })
}

/// The last token of the block at `block`, when it is the last part before `end` and holds one
/// statement of this kind and nothing in it but calls.
fn only(file: &FileText<'_>, block: usize, end: usize, kind: NodeKind) -> Option<u32> {
    let nodes = &file.tree.nodes;
    let (around, inside) = (nodes.get(block)?, nodes.get(block + 1)?);
    let is_only = around.kind == NodeKind::Block
        && inside.kind == kind
        && end_of(nodes, block) == end
        && end_of(nodes, block + 1) == end;
    let mut parts = nodes.get(block + 2..end)?.iter();
    if !is_only || !parts.all(|node| node.kind == NodeKind::Call) {
        return None;
    }
    let tokens = file.tokens;
    if tokens.text(around.token, file.text) == b"{" {
        let mate = *tokens.mate.get(around.token as usize)?;
        return (mate != Tokens::NONE && mate > inside.token).then_some(mate);
    }
    let rest = tokens.kind.get(inside.token as usize..)?;
    let length = rest.iter().position(|own| *own == TokenKind::LineEnd)?;
    let length = u32::try_from(length).ok()?;
    inside.token.checked_add(length)?.checked_sub(1)
}

/// `if err != nil { return …, err }`, also behind `x := f();`.
fn error_test(file: &FileText<'_>, at: usize) -> Option<TokenSpan> {
    let nodes = &file.tree.nodes;
    let node = nodes.get(at)?;
    if node.has(Node::CHAINED) {
        return None;
    }
    let block = end_of(nodes, at + 1);
    let last = only(file, block, end_of(nodes, at), NodeKind::Return)?;
    let brace = nodes.get(block)?.token;
    let text = |token: u32| file.tokens.text(token, file.text);
    let name = brace.checked_sub(3)?;
    let before = text(name.checked_sub(1)?);
    let is_test = is_error(text(name))
        && text(name + 1) == b"!="
        && text(name + 2) == b"nil"
        && matches!(before, b"if" | b";");
    // Without its name the error is dropped, which is a decision.
    let returned = nodes.get(block + 1)?.token;
    // `last.err` and `Result{err: nil}` have a field with that name.
    let is_name = |token: u32| {
        text(token) == text(name) && text(token - 1) != b"." && text(token + 1) != b":"
    };
    let is_passed = is_test && (returned + 1..last).any(is_name);
    is_passed.then_some(TokenSpan {
        first: if before == b"if" { node.token } else { brace },
        last,
    })
}

/// `err`, `closeErr`, `lastError`. Another name can be a value that is there or not.
fn is_error(name: &[u8]) -> bool {
    let name = name.to_ascii_lowercase();
    name.ends_with(b"err") || name.ends_with(b"error")
}
