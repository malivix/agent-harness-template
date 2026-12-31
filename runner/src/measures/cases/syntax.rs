//! Keep the names in each pattern before the reader releases the syntax tree.
use crate::engine::Notes;
use crate::engine::answer::Reason;
use crate::engine::facts::{
    FileText, ItemKind, MemberKind, Node, NodeKind, SourceLanguage, TokenKind, TypeForm,
};
use crate::measures::marks::code::Code;

pub(super) const CHOICE: u16 = 0;
pub(super) const MEMBER: u16 = 1;
pub(super) const DECISION: u16 = 2;
pub(super) const OWNER: u16 = 3;
pub(super) const PATTERN: u16 = 4;
pub(super) const DEFAULT: u16 = 5;
pub(super) const UNSURE: u16 = 6;
pub(super) const END: u16 = 7;
pub(super) const CHAIN: u16 = 8;
pub(super) const SPELLING: u16 = 9;
pub(super) const NEVER: i64 = 2;
pub(super) const EMPTY: i64 = 1;

pub(super) fn value<'a>(code: &Code<'a>, token: u32) -> &'a str {
    let text = code.text(token);
    if code.kind(token) == TokenKind::Text {
        text.trim_matches(['\'', '"'])
    } else {
        text
    }
}

fn spelling(code: &Code<'_>, notes: &mut Notes<'_>, equals: u32) -> Result<(), Reason> {
    if code.text(equals) == "="
        && matches!(code.kind(equals + 1), TokenKind::Text | TokenKind::Number)
    {
        notes.add(
            SPELLING,
            code.line(equals),
            Some(value(code, equals + 1)),
            0,
        )?;
    }
    Ok(())
}

pub(in crate::measures) fn choices(code: &Code<'_>, notes: &mut Notes<'_>) -> Result<(), Reason> {
    let tree = code.file.tree;
    for choice in &tree.types {
        if choice.form != TypeForm::Choice {
            continue;
        }
        let item = tree
            .items
            .get(choice.item as usize)
            .ok_or(Reason::PartUnread)?;
        let name = code.text(item.name);
        notes.add(CHOICE, code.line(item.name), Some(name), 0)?;
        for member in choice.members.of(&tree.members) {
            if member.kind == MemberKind::Variant {
                notes.add(
                    MEMBER,
                    code.line(member.name),
                    Some(value(code, member.name)),
                    0,
                )?;
                spelling(code, notes, member.name + 1)?;
            }
        }
    }
    if code.file.language == SourceLanguage::Go {
        go_constants(code, notes)?;
    }
    Ok(())
}

/// Only typed constants form a set. An omitted expression repeats the last
/// typed declaration within the same const group.
fn go_constants(code: &Code<'_>, notes: &mut Notes<'_>) -> Result<(), Reason> {
    let tree = code.file.tree;
    let types: std::collections::HashSet<_> = tree
        .items
        .iter()
        .filter(|item| item.kind == ItemKind::Type)
        .map(|item| code.text(item.name))
        .collect();
    let mut groups = (0..code.len())
        .filter(|&at| code.text(at) == "const")
        .peekable();
    let mut until = 0;
    for item in &tree.items {
        if item.kind != ItemKind::Constant || item.is_local {
            continue;
        }
        while let Some(at) = groups.next_if(|&at| at < item.name) {
            until = code.close(at + 1);
        }
        let name = item.name;
        if item.signature.last > name {
            let ty = code.text(name + 1);
            if !types.contains(ty) {
                until = 0;
                continue;
            }
            notes.add(CHOICE, code.line(name), Some(ty), 0)?;
        } else if name >= until || item.span.last > name {
            until = 0;
            continue;
        }
        notes.add(MEMBER, code.line(name), Some(code.text(name)), 0)?;
        spelling(code, notes, name + 2)?;
    }
    Ok(())
}

/// Direct children only. Nested decisions have patterns of their own.
pub(super) fn children(nodes: &[Node], at: usize) -> impl Iterator<Item = (usize, &Node)> {
    let end = at + 1 + nodes[at].size as usize;
    let mut next = at + 1;
    std::iter::from_fn(move || {
        let i = next;
        if i >= end {
            return None;
        }
        let node = nodes.get(i)?;
        next += 1 + node.size as usize;
        Some((i, node))
    })
}

pub(super) fn empty(code: &Code<'_>, block: &Node) -> bool {
    if block.size == 0 {
        return true;
    }
    let mut at = block.token;
    while matches!(code.kind(at), TokenKind::LineEnd | TokenKind::Indent)
        || matches!(code.text(at), "{" | ":" | "=>")
    {
        at += 1;
    }
    if code.text(at) == "return" {
        at += 1;
        if matches!(
            code.kind(at),
            TokenKind::LineEnd | TokenKind::Dedent | TokenKind::End
        ) {
            return true;
        }
    }
    matches!(
        code.text(at),
        "null"
            | "None"
            | "nil"
            | "undefined"
            | "pass"
            | "break"
            | "return"
            | "''"
            | "\"\""
            | ";"
            | "}"
    ) || (code.text(at) == "(" && code.text(at + 1) == ")")
}

/// A written assignment to never tests the type of this same subject.
fn fallback(code: &Code<'_>, block: &Node, subject: u32) -> i64 {
    let mut at = block.token;
    while matches!(code.text(at), "{" | ":") {
        at += 1;
    }
    if code.file.language == SourceLanguage::TypeScript
        && code.is_name(subject)
        && matches!(code.text(at), "const" | "let")
        && code.text(at + 2) == ":"
        && code.text(at + 3) == "never"
        && code.text(at + 4) == "="
        && code.text(at + 5) == code.text(subject)
        && matches!(code.text(at + 6), ";" | "}")
    {
        return NEVER;
    }
    i64::from(empty(code, block))
}

fn pattern(code: &Code<'_>, notes: &mut Notes<'_>, first: u32, end: u32) -> Result<(), Reason> {
    let mut at = first;
    while at < end {
        let word = code.text(at);
        if word == "if" {
            notes.add(UNSURE, code.line(at), None, 0)?;
            break;
        }
        if word != "case"
            && word != "_"
            && matches!(
                code.kind(at),
                TokenKind::Name | TokenKind::Text | TokenKind::Number
            )
        {
            if matches!(code.text(at + 1), "." | "::") {
                if !matches!(code.text(at + 3), "." | "::") {
                    notes.add(OWNER, code.line(at), Some(word), 0)?;
                }
            } else {
                notes.add(PATTERN, code.line(at), Some(value(code, at)), 0)?;
            }
        }
        at = code.close(at) + 1;
    }
    Ok(())
}

/// Consecutive comparisons of one subject. Reject compound conditions.
fn chain(code: &Code<'_>, notes: &mut Notes<'_>, mut at: usize) -> Result<(), Reason> {
    let nodes = &code.file.tree.nodes;
    let mut subject = None;
    let mut values = Vec::new();
    let mut last = None;
    loop {
        let mut parts = children(nodes, at);
        let Some((_, cond)) = parts.next() else {
            return Ok(());
        };
        let Some((_, block)) = parts.next() else {
            return Ok(());
        };
        let mut first = cond.token;
        while matches!(code.text(first), "(" | "if" | "elif") {
            first += 1;
        }
        if !code.is_name(first) || !matches!(code.text(first + 1), "==" | "===" | "is") {
            return Ok(());
        }
        let current = code.text(first);
        if subject
            .replace(current)
            .is_some_and(|earlier| earlier != current)
        {
            return Ok(());
        }
        let start = first + 2;
        let end = if matches!(code.text(start + 1), "." | "::") {
            start + 3
        } else {
            start + 1
        };
        if end > block.token
            || (end..block.token).any(|p| !matches!(code.text(p), ")" | ":" | "{" | "\n" | ""))
        {
            return Ok(());
        }
        values.push((start, end));
        let Some((next, other)) = parts.next() else {
            break;
        };
        if other.kind == NodeKind::If {
            at = next;
            continue;
        }
        last = Some(other);
        break;
    }
    if values.len() < 2 {
        return Ok(());
    }
    for (first, end) in values {
        pattern(code, notes, first, end)?;
    }
    if let Some(block) = last {
        notes.add(
            DEFAULT,
            code.line(block.token),
            None,
            i64::from(empty(code, block)),
        )?;
    }
    Ok(())
}

/// A simple type written on a parameter outranks a guess from its cases.
fn parameters<'a>(code: &Code<'a>) -> std::collections::HashMap<(u32, &'a str), &'a str> {
    let tree = code.file.tree;
    let mut types = std::collections::HashMap::new();
    for function in &tree.functions {
        for param in function.parameters.of(&tree.parameters) {
            if let (Some(name), Some(ty)) = (param.name, param.written)
                && ty.first == ty.last
            {
                types.insert((function.name, code.text(name)), code.text(ty.first));
            }
        }
    }
    types
}

pub(super) fn note(file: &FileText<'_>, notes: &mut Notes<'_>) -> Result<(), Reason> {
    let code = Code::new(file);
    choices(&code, notes)?;
    super::value::lists(&code, notes)?;
    let nodes = &file.tree.nodes;
    let mut functions = file.tree.functions.iter().peekable();
    let mut stack = Vec::new();
    let types = parameters(&code);
    for (i, node) in nodes.iter().enumerate() {
        if !(node.kind == NodeKind::Switch
            || (node.kind == NodeKind::If && !node.has(Node::CHAINED)))
            || code.is_test(node.token)
        {
            continue;
        }
        while let Some(fun) = functions.next_if(|f| f.span.first <= node.token) {
            let end = fun.node.index() + 1 + nodes[fun.node.index()].size as usize;
            stack.push((fun.span.last, fun.name, end));
        }
        while stack.last().is_some_and(|(end, _, _)| *end < node.token) {
            stack.pop();
        }
        if node.kind == NodeKind::Switch {
            super::table::read(
                &code,
                notes,
                i,
                stack.last().map(|(_, name, _)| *name),
                &types,
            )?;
        }
        notes.add(
            DECISION,
            code.line(node.token),
            stack.last().map(|(_, name, _)| code.text(*name)),
            0,
        )?;
        if stack
            .last()
            .is_some_and(|(_, _, end)| *end == i + 1 + node.size as usize)
        {
            notes.add(END, code.line(node.token), None, 0)?;
        }
        let mut subject = node.token + 1;
        if code.text(subject) == "(" {
            subject += 1;
        }
        if let Some((_, name, _)) = stack.last()
            && let Some(&ty) = types.get(&(*name, code.text(subject)))
            && matches!(
                code.text(subject + 1),
                ")" | ":" | "{" | "==" | "===" | "is"
            )
        {
            notes.add(OWNER, code.line(subject), Some(ty), 0)?;
        }
        if node.kind == NodeKind::If {
            notes.add(CHAIN, code.line(node.token), None, 0)?;
            chain(&code, notes, i)?;
            continue;
        }
        branches(&code, notes, i, subject)?;
    }
    Ok(())
}

fn branches(code: &Code<'_>, notes: &mut Notes<'_>, i: usize, subject: u32) -> Result<(), Reason> {
    let nodes = &code.file.tree.nodes;
    for (arm, branch) in children(nodes, i) {
        if !matches!(branch.kind, NodeKind::Arm | NodeKind::DefaultArm) {
            continue;
        }
        let Some((_, block)) =
            children(nodes, arm).find(|(_, child)| child.kind == NodeKind::Block)
        else {
            notes.add(UNSURE, code.line(branch.token), None, 0)?;
            continue;
        };
        if branch.kind == NodeKind::DefaultArm {
            notes.add(
                DEFAULT,
                code.line(branch.token),
                None,
                fallback(code, block, subject),
            )?;
        } else {
            pattern(code, notes, branch.token, block.token)?;
        }
    }
    Ok(())
}
