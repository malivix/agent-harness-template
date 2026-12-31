//! Group related arms before the syntax tree is released.
use super::{ANSWER, EVENT, EVENT_TYPE, GROUP, STATE, STATE_TYPE, TABLE, UNCERTAIN, syntax};
use crate::engine::{
    Notes,
    answer::Reason,
    facts::{Node, NodeKind, TokenKind},
};
use crate::measures::marks::code::Code;
use std::collections::HashMap;
use syntax::{children, empty, value};

struct Arm<'a> {
    label: &'a Node,
    index: usize,
    block: &'a Node,
}

fn arms(nodes: &[Node], parent: usize) -> impl Iterator<Item = Arm<'_>> {
    children(nodes, parent).filter_map(move |(i, label)| {
        if !matches!(label.kind, NodeKind::Arm | NodeKind::DefaultArm) {
            return None;
        }
        let (index, block) = children(nodes, i).find(|(_, child)| child.kind == NodeKind::Block)?;
        Some(Arm {
            label,
            index,
            block,
        })
    })
}

fn nested(nodes: &[Node], arm: &Arm<'_>) -> Option<usize> {
    children(nodes, arm.index).find_map(|(i, child)| (child.kind == NodeKind::Switch).then_some(i))
}

fn subject(code: &Code<'_>, index: usize) -> u32 {
    let at = code.file.tree.nodes[index].token + 1;
    if code.text(at) == "(" { at + 1 } else { at }
}

fn labels(
    code: &Code<'_>,
    notes: &mut Notes<'_>,
    kind: u16,
    first: u32,
    end: u32,
) -> Result<(), Reason> {
    let line = code.line(first);
    let mut at = first;
    while at < end {
        let word = code.text(at);
        if matches!(word, "if" | "when") {
            return notes.add(UNCERTAIN, line, None, 0);
        }
        if matches!(
            code.kind(at),
            TokenKind::Name | TokenKind::Text | TokenKind::Number
        ) && !matches!(word, "case" | "_" | "default")
        {
            if matches!(code.text(at + 1), "." | "::") {
                let ty = if kind == STATE {
                    STATE_TYPE
                } else {
                    EVENT_TYPE
                };
                if !matches!(code.text(at + 3), "." | "::") {
                    notes.add(ty, line, Some(word), 0)?;
                }
            } else {
                notes.add(kind, line, Some(value(code, at)), 0)?;
            }
        }
        at = code.close(at) + 1;
    }
    Ok(())
}

fn pair(code: &Code<'_>, notes: &mut Notes<'_>, arm: &Arm<'_>) -> Result<(), Reason> {
    let mut start = arm.label.token;
    let end = arm.block.token;
    let line = code.line(start);
    if code.text(start) == "case" {
        start += 1;
    }
    if arm.label.kind == NodeKind::DefaultArm || code.text(start) == "_" {
        notes.add(GROUP, line, None, 0)?;
        if !empty(code, arm.block) {
            notes.add(ANSWER, line, None, 0)?;
        }
        return Ok(());
    }
    while start < end {
        let (first, last) = if code.text(start) == "(" {
            (start + 1, code.close(start))
        } else {
            (start, end)
        };
        let Some(comma) = (first..last).find(|&at| code.text(at) == ",") else {
            return notes.add(UNCERTAIN, line, None, 0);
        };
        notes.add(GROUP, line, None, 0)?;
        labels(code, notes, STATE, first, comma)?;
        notes.add(ANSWER, line, None, 0)?;
        labels(code, notes, EVENT, comma + 1, last)?;
        if code.text(last + 1) == "if" {
            return notes.add(UNCERTAIN, line, None, 0);
        }
        if code.text(last + 1) != "|" {
            break;
        }
        start = last + 2;
    }
    Ok(())
}

fn branch(code: &Code<'_>, notes: &mut Notes<'_>, arm: &Arm<'_>) -> Result<(), Reason> {
    let nodes = &code.file.tree.nodes;
    let line = code.line(arm.label.token);
    notes.add(GROUP, line, None, 0)?;
    labels(code, notes, STATE, arm.label.token, arm.block.token)?;
    if let Some(inner) = nested(nodes, arm) {
        for child in arms(nodes, inner) {
            let fallback = child.label.kind == NodeKind::DefaultArm;
            if fallback && empty(code, child.block) {
                continue;
            }
            notes.add(ANSWER, code.line(child.label.token), None, 0)?;
            labels(code, notes, EVENT, child.label.token, child.block.token)?;
        }
    } else if arm.label.kind != NodeKind::DefaultArm || !empty(code, arm.block) {
        notes.add(ANSWER, line, None, 0)?;
    }
    Ok(())
}

pub(in crate::measures::cases) fn read(
    code: &Code<'_>,
    notes: &mut Notes<'_>,
    i: usize,
    owner: Option<u32>,
    types: &HashMap<(u32, &str), &str>,
) -> Result<(), Reason> {
    let nodes = &code.file.tree.nodes;
    let state = subject(code, i);
    let pair_form = code.text(state + 1) == ",";
    let event = if pair_form {
        state + 2
    } else if let Some(index) = arms(nodes, i).find_map(|arm| nested(nodes, &arm)) {
        subject(code, index)
    } else {
        return Ok(());
    };
    let line = code.line(nodes[i].token);
    notes.add(
        TABLE,
        line,
        owner.map(|n| code.text(n)),
        i64::from(pair_form),
    )?;
    if let Some(fun) = owner {
        for (kind, at) in [(STATE_TYPE, state), (EVENT_TYPE, event)] {
            if let Some(ty) = types.get(&(fun, code.text(at))) {
                notes.add(kind, line, Some(ty), 0)?;
            }
        }
    }
    for arm in arms(nodes, i) {
        if pair_form {
            pair(code, notes, &arm)?;
        } else {
            if let Some(inner) = nested(nodes, &arm)
                && code.text(subject(code, inner)) != code.text(event)
            {
                notes.add(UNCERTAIN, code.line(arm.label.token), None, 0)?;
                continue;
            }
            branch(code, notes, &arm)?;
        }
    }
    Ok(())
}
