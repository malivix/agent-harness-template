//! An output position collects one expression from each possible return.
use crate::engine::answer::Reason;
use crate::engine::facts::{KeptFunction, Node, NodeKind, SourceLanguage, TokenKind};
use std::ops::Range;

pub(super) struct Outputs {
    pub(super) count: usize,
    pub(super) returns: Vec<usize>,
    pub(super) slot: Vec<Option<usize>>,
}

pub(super) fn find(f: &KeptFunction, statement: &[usize]) -> Result<Outputs, Reason> {
    let (ends, type_commas) = f.node_boundaries();
    let mut result = Outputs {
        count: 0,
        returns: Vec::new(),
        slot: vec![None; statement.len()],
    };
    let mut skip = 1;
    for (i, node) in f.nodes.iter().enumerate().skip(1) {
        if i < skip {
            continue;
        }
        // A literal Python loop retains a false edge in the graph even
        // when there is no way past it. Do not rely on that edge.
        if node.kind == NodeKind::Loop
            && f.language == SourceLanguage::Python
            && f.tokens.text(node.token, &f.text) == b"while"
            && f.tokens.text(node.token + 1, &f.text) == b"True"
            && f.tokens.text(node.token + 2, &f.text) == b":"
        {
            return Err(Reason::UnknownForm);
        }
        if matches!(node.kind, NodeKind::Closure | NodeKind::Function) {
            if result.slot[node.token as usize].is_some() {
                return Err(Reason::UnknownForm);
            }
            skip = i + 1 + node.size as usize;
            continue;
        }
        let explicit = node.kind == NodeKind::Return && !node.has(Node::ON_ERROR);
        let first = node.token + u32::from(explicit);
        let end = ends[i];
        if !explicit && !tail(f, i, end) {
            continue;
        }
        if first >= end {
            return Err(Reason::UnknownForm);
        }
        let parts = parts(f, first, end, &type_commas)?;
        if parts.is_empty() || (result.count != 0 && result.count != parts.len()) {
            return Err(Reason::UnknownForm);
        }
        result.count = parts.len();
        result.returns.push(statement[node.token as usize]);
        for (index, range) in parts.into_iter().enumerate() {
            result.slot[range].fill(Some(index));
        }
    }
    if result.count == 0 {
        return Err(Reason::UnknownForm);
    }
    Ok(result)
}

fn tail(f: &KeptFunction, i: usize, end: u32) -> bool {
    let node = f.nodes[i];
    f.language == SourceLanguage::Rust
        && node.kind == NodeKind::Statement
        && i + 1 + node.size as usize == f.nodes.len()
        && f.tokens.text(end, &f.text) == b"}"
        && f.tokens.kind.get(end as usize + 1) == Some(&TokenKind::End)
}

fn parts(
    f: &KeptFunction,
    mut begin: u32,
    mut end: u32,
    type_commas: &std::collections::HashSet<u32>,
) -> Result<Vec<Range<usize>>, Reason> {
    let word = |i| f.tokens.text(i, &f.text);
    let list = matches!(
        f.language,
        SourceLanguage::JavaScript | SourceLanguage::TypeScript | SourceLanguage::Script
    );
    let outer = |first: u32, last: u32| f.tokens.mate[first as usize] == last - 1;
    if list && end >= begin + 3 && word(end - 2) == b"as" && word(end - 1) == b"const" {
        end -= 2;
    }
    while begin < end && word(begin) == b"(" && outer(begin, end) {
        begin += 1;
        end -= 1;
    }
    if begin >= end {
        return Err(Reason::UnknownForm);
    }
    if list {
        if word(begin) != b"[" {
            return Ok(std::iter::once(begin as usize..end as usize).collect());
        }
        if !outer(begin, end) {
            return Err(Reason::UnknownForm);
        }
        begin += 1;
        end -= 1;
    }
    let mut items = Vec::new();
    let mut i = begin;
    while i < end {
        let token = word(i);
        if i == begin
            && (token == b"..." && list || token == b"*" && f.language == SourceLanguage::Python)
        {
            return Err(Reason::UnknownForm);
        }
        if token == b"," && !type_commas.contains(&i) {
            if begin == i {
                return Err(Reason::UnknownForm);
            }
            items.push(begin as usize..i as usize);
            begin = i + 1;
        }
        let close = f.tokens.mate[i as usize];
        i = if close > i && close < end {
            close + 1
        } else {
            i + 1
        };
    }
    if begin < end {
        items.push(begin as usize..end as usize);
    }
    Ok(items)
}
