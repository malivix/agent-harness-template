//! What runs outside of the functions with a name. Python and TypeScript run such code when they load
//! a file, and a handler without a name counts here as well.

use super::NAME;
use super::error_ends::{Code, error_ends};
use crate::engine::Notes;
use crate::engine::answer::Reason;
use crate::engine::facts::{FileRecord, FileText, NodeKind, Operator, TokenKind, Tokens};
use crate::measures::UnitName;

/// It chooses what runs next.
const DECISION: u16 = 1;
/// It ends in an error or handles one.
const ERROR: u16 = 2;
/// As in `ErrorEnd`.
const SHARED: u16 = 4;
/// As in `ErrorEnd`.
const PASSED: u16 = 8;
/// It does something, so a report about the file knows it.
const RUNS: u16 = 16;

/// A statement, or an end in an error.
#[derive(Clone, Copy, Debug)]
pub(super) struct Outside {
    pub(super) line: u32,
    /// The last line that belongs to the same statement.
    pub(super) last: u32,
    kind: u16,
}

impl Outside {
    pub(super) fn is_decision(self) -> bool {
        self.kind & DECISION != 0
    }

    pub(super) fn is_error(self) -> bool {
        self.kind & ERROR != 0
    }

    pub(super) fn is_shared(self) -> bool {
        self.kind & SHARED != 0
    }

    pub(super) fn is_passed(self) -> bool {
        self.kind & PASSED != 0
    }

    pub(super) fn runs(self) -> bool {
        self.kind & RUNS != 0
    }
}

/// Writes down the statements in reading order and then the ends in an error.
pub(super) fn note(file: &FileText<'_>, notes: &mut Notes<'_>) -> Result<(), Reason> {
    let (nodes, tokens) = (&file.tree.nodes, file.tokens);
    let end_of = |at: usize, size: u32| at + 1 + size as usize;
    let token_at = |at: usize| nodes.get(at).map_or(u32::MAX, |node| node.token);
    let mut found: Vec<Outside> = Vec::new();
    // Each statement around this place: the node after it, and its number in `found`.
    let mut open: Vec<(usize, usize)> = Vec::new();
    let mut functions = Vec::new();
    let mut at = 0;
    while let Some(node) = nodes.get(at) {
        let end = end_of(at, node.size);
        while open.pop_if(|(last, _)| *last <= at).is_some() {}
        if node.kind == NodeKind::Function {
            functions.push((node.token, token_at(end)));
            at = end;
            continue;
        }
        if node.kind == NodeKind::Call
            && let Some(around) = open.last().and_then(|(_, own)| found.get_mut(*own))
        {
            around.kind |= RUNS;
        }
        let kind = if matches!(node.kind, NodeKind::If | NodeKind::Loop | NodeKind::Switch) {
            Some(DECISION | RUNS)
        } else if matches!(node.kind, NodeKind::Throw | NodeKind::Return) {
            Some(RUNS)
        } else {
            (node.kind == NodeKind::Statement).then_some(0)
        };
        if let Some(kind) = kind {
            let start = tokens.start.get(node.token as usize).copied();
            let line = tokens.line_of(start.unwrap_or_default());
            let last = last_line(tokens, node.token, token_at(end), line);
            open.push((end, found.len()));
            found.push(Outside { line, last, kind });
        }
        at += 1;
    }
    for end in error_ends(Code::of(file), None) {
        let before = functions.partition_point(|(first, _)| *first <= end.token);
        let around = before.checked_sub(1).and_then(|own| functions.get(own));
        if around.is_none_or(|(_, last)| *last <= end.token) {
            let shared = if end.is_shared { SHARED } else { 0 };
            let passed = if end.is_passed { PASSED } else { 0 };
            found.push(Outside {
                line: end.line,
                last: end.line,
                kind: ERROR | shared | passed,
            });
        }
    }
    for own in found {
        notes.add(own.kind, own.line, None, i64::from(own.last))?;
    }
    Ok(())
}

/// The last line of a statement that starts at `token` in `line`: it goes on for as long as a bracket is
/// open. The next statement starts at `end`.
fn last_line(tokens: &Tokens, token: u32, end: u32, line: u32) -> u32 {
    let mut last = line;
    let mut at = token;
    while at < end
        && let (Some(kind), Some(start)) = (
            tokens.kind.get(at as usize),
            tokens.start.get(at as usize).copied(),
        )
    {
        let is_end = *kind == TokenKind::Operator
            && tokens.value.get(at as usize) == Some(&Operator::Semicolon.code());
        if is_end || *kind == TokenKind::LineEnd || tokens.line_of(start) > last {
            break;
        }
        let mate = tokens.mate.get(at as usize).copied();
        if let Some(mate) = mate.filter(|mate| *mate > at && *mate != Tokens::NONE) {
            let closes = tokens.start.get(mate as usize).copied();
            last = last.max(tokens.line_of(closes.unwrap_or(start)));
            at = mate;
        }
        at += 1;
    }
    last
}

/// What [`note`] wrote about a file.
pub(super) fn noted(record: &FileRecord) -> impl Iterator<Item = Outside> + '_ {
    let notes = record.notes_of(UnitName(NAME)).iter();
    notes.map(|note| Outside {
        line: note.line,
        last: u32::try_from(note.value).unwrap_or(note.line),
        kind: note.kind,
    })
}
