//! The names that a loop of Python runs over: `for a in ("b", "c"):`.

use super::super::facts::{FileText, TokenKind};
use super::rows::position;

/// How far back a loop is looked for, in tokens. It keeps the work for a file linear.
const REACH: usize = 256;

/// The tokens of the plain texts that the name at `token` stands for one after the other. `None`
/// when that is not certain: the loop is far away or over something else, or the name may have got
/// another value since.
pub(super) fn looped(file: &FileText<'_>, token: u32) -> Option<Vec<u32>> {
    let tokens = file.tokens;
    let kind = |at: usize| tokens.kind.get(at).copied();
    let text = |at: usize| tokens.text(position(at), file.text);
    let end = token as usize;
    let name = (kind(end)? == TokenKind::Name).then(|| text(end))?;
    // Blocks that end before the call and start further up.
    let mut closed = 0_u32;
    let mut at = end;
    while at > end.saturating_sub(REACH) {
        at -= 1;
        let kind = kind(at)?;
        if kind == TokenKind::Dedent {
            closed += 1;
        } else if kind == TokenKind::Indent && closed > 0 {
            closed -= 1;
        } else if kind == TokenKind::Indent {
            if let Some(found) = header(file, at, name) {
                return Some(found);
            }
        } else if kind == TokenKind::Name && text(at) == name && !is_only_read(file, at) {
            return None;
        }
    }
    None
}

/// The texts in the head of the block that starts at `indent`, when it is a loop with `name`.
fn header(file: &FileText<'_>, indent: usize, name: &[u8]) -> Option<Vec<u32>> {
    let tokens = file.tokens;
    let text = |at: usize| tokens.text(position(at), file.text);
    let mut colon = indent.checked_sub(1)?;
    while tokens.kind[colon] == TokenKind::LineEnd {
        colon = colon.checked_sub(1)?;
    }
    let last = colon.checked_sub(1)?;
    let first = tokens.mate.get(last).map(|&mate| mate as usize)?;
    let start = first.checked_sub(3).filter(|_| first < last)?;
    let is_loop = text(colon) == b":"
        && text(start) == b"for"
        && text(start + 1) == name
        && text(start + 2) == b"in"
        && matches!(text(first), b"(" | b"[");
    // `("a")` is the text itself, and a loop runs over its letters.
    if !is_loop || (text(first) == b"(" && text(first + 2) != b",") {
        return None;
    }
    let mut found = Vec::new();
    for (index, at) in (first + 1..last).enumerate() {
        match index % 2 {
            0 if tokens.kind[at] == TokenKind::Text => found.push(position(at)),
            1 if text(at) == b"," => {}
            _ => return None,
        }
    }
    Some(found)
}

/// True for the `a` of `f(a)` and `b[a]`. Each other form may give it a value.
fn is_only_read(file: &FileText<'_>, name: usize) -> bool {
    let text = |at: usize| file.tokens.text(position(at), file.text);
    let kind = |at: usize| file.tokens.kind.get(at);
    let is_inside = name >= 2
        && matches!(
            (text(name - 1), text(name + 1)),
            (b"(", b")") | (b"[", b"]")
        );
    is_inside && (kind(name - 2) == Some(&TokenKind::Name) || matches!(text(name - 2), b")" | b"]"))
}
