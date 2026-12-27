//! The row `atoms-of-confusion`: a ternary inside of a ternary, and `&&` beside `||` without
//! brackets.

use super::code::Code;
use super::{ATOM, Mark};
use crate::engine::facts::{Keyword, NodeKind, Operator, SourceLanguage, TokenKind};

pub(super) fn find(code: &Code<'_>, marks: &mut Vec<Mark>) {
    nested(code, marks);
    mixed(code, marks);
}

fn nested(code: &Code<'_>, marks: &mut Vec<Mark>) {
    // The ternaries and functions around a node, each with the node behind it. A function in a
    // ternary starts anew.
    let mut around: Vec<(usize, Option<u32>)> = Vec::new();
    let brackets = brackets(code);
    let bracket = |token: u32| brackets.get(token as usize);
    for (at, node) in code.file.tree.nodes.iter().enumerate() {
        while around.pop_if(|(end, _)| *end <= at).is_some() {}
        let own = (node.kind == NodeKind::Ternary).then_some(node.token);
        if own.is_none() && !matches!(node.kind, NodeKind::Closure | NodeKind::Function) {
            continue;
        }
        // A chain of three has one finding.
        let outer = around.last().and_then(|(_, outer)| *outer);
        let is_first = around.len() < 2 || around[around.len() - 2].1.is_none();
        if let (Some(own), Some(outer)) = (own, outer)
            && is_first
            // A bracket around one of them shows which part belongs where.
            && bracket(own) == bracket(outer)
        {
            let text = "a ternary inside of a ternary";
            marks.push(Mark::new(ATOM, code.line(own), text));
        }
        around.push((at + 1 + node.size as usize, own));
    }
}

/// The innermost open bracket around each token.
fn brackets(code: &Code<'_>) -> Vec<Option<u32>> {
    let mut open = Vec::new();
    let around = (0..code.len()).map(|token| {
        let mate = code.mate(token);
        if mate.is_some_and(|mate| mate < token) {
            open.pop();
        }
        let own = open.last().copied();
        if mate.is_some_and(|mate| mate > token) {
            open.push(token);
        }
        own
    });
    around.collect()
}

fn mixed(code: &Code<'_>, marks: &mut Vec<Mark>) {
    // The tree knows which `||` is an operator and not the start of a closure.
    let nodes = code.file.tree.nodes.iter();
    let nodes = nodes.filter(|node| matches!(node.kind, NodeKind::And | NodeKind::Or));
    let all = nodes.map(|node| (node.token, node.kind == NodeKind::And));
    let mut all: Vec<(u32, bool)> = all.collect();
    all.sort_unstable();
    let mut logic = all.into_iter().peekable();
    // The kinds seen since the last border, for each open bracket.
    let mut open: Vec<Option<bool>> = vec![None];
    for token in 0..code.len() {
        if let Some((_, is_and)) = logic.next_if(|(at, _)| *at == token) {
            if let Some(last) = open.last_mut() {
                if last.is_some_and(|before| before != is_and) {
                    let text = "`and` beside `or` without brackets";
                    marks.push(Mark::new(ATOM, code.line(token), text));
                }
                *last = Some(is_and);
            }
        } else if ends_value(code, token)
            && let Some(last) = open.last_mut()
        {
            *last = None;
        } else if code.kind(token) == TokenKind::Operator && code.mate(token).is_some() {
            if matches!(code.text(token), "(" | "[" | "{") {
                open.push(None);
            } else if open.len() > 1 {
                open.pop();
            }
        }
    }
}

/// True for a token that no `&&` reaches over.
fn ends_value(code: &Code<'_>, token: u32) -> bool {
    #[rustfmt::skip]
    const LAYOUT: &[TokenKind] = &[
        TokenKind::LineEnd, TokenKind::Indent, TokenKind::Dedent, TokenKind::TemplateStart,
        TokenKind::TemplateEnd,
    ];
    #[rustfmt::skip]
    const WORDS: &[Keyword] = &[
        Keyword::Return, Keyword::If, Keyword::Else, Keyword::Let, Keyword::Const, Keyword::For,
        Keyword::Lambda,
    ];
    #[rustfmt::skip]
    const SIGNS: &[Operator] = &[
        Operator::Colon, Operator::Comma, Operator::Define, Operator::Equal, Operator::FatArrow,
        Operator::Semicolon,
    ];
    // In Rust it hands an error on and ends nothing.
    let is_choice =
        code.is(token, Operator::Question) && code.file.language != SourceLanguage::Rust;
    LAYOUT.contains(&code.kind(token))
        || WORDS.iter().any(|&word| code.is_word(token, word))
        || SIGNS.iter().any(|&sign| code.is(token, sign))
        || is_choice
}
