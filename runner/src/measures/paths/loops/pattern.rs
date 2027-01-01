//! Conservative local patterns. No estimate of the number of iterations.
use super::{BOUNDED, OPEN, SHRINKING};
use crate::engine::answer::Reason;
use crate::engine::facts::{FileText, Node, NodeKind, SourceLanguage, TokenKind};
use std::hash::{DefaultHasher, Hash, Hasher};

fn children(nodes: &[Node], i: usize) -> impl Iterator<Item = usize> + '_ {
    let end = i + 1 + nodes[i].size as usize;
    let mut at = i + 1;
    std::iter::from_fn(move || {
        if at >= end {
            return None;
        }
        let child = at;
        at += 1 + nodes[at].size as usize;
        Some(child)
    })
}

pub(super) fn classify(
    file: &FileText<'_>,
    i: usize,
    left: &mut usize,
) -> Result<(u16, String), Reason> {
    let nodes = &file.tree.nodes;
    let own = nodes[i];
    let body = children(nodes, i).find(|&n| nodes[n].kind == NodeKind::Block);
    let (begin, end) = if own.has(Node::AFTER) {
        let condition = children(nodes, i)
            .find(|&n| nodes[n].kind == NodeKind::Condition)
            .ok_or(Reason::UnknownForm)?;
        let first = nodes[condition].token;
        let close = file.tokens.mate[first as usize];
        if close as usize >= file.tokens.len() || close <= first {
            return Err(Reason::UnknownForm);
        }
        (first, close + 1)
    } else {
        (own.token, body.map_or(own.token + 1, |b| nodes[b].token))
    };
    // Headers can contain other loops. Bound the total bytes visited across the file.
    let length = file.tokens.start[end as usize].saturating_sub(file.tokens.start[begin as usize]);
    *left = left.checked_sub(length as usize).ok_or(Reason::WorkLimit)?;
    let words: Vec<_> = (begin..end)
        .map(|p| file.tokens.text(p, file.text))
        .collect();
    let mut hash = DefaultHasher::new();
    own.has(Node::AFTER).hash(&mut hash);
    words.hash(&mut hash);
    let key = format!("{:016x}", hash.finish());
    let bound = body.and_then(|block| class(file, block, begin as usize, &words));
    Ok((bound.unwrap_or(OPEN), key))
}

fn class(file: &FileText<'_>, block: usize, begin: usize, words: &[&[u8]]) -> Option<u16> {
    let (&first, rest) = words.split_first()?;
    let (offset, header) = match rest {
        [b"(", inside @ .., b")"]
            if file.tokens.mate[begin + 1] as usize == begin + words.len() - 1 =>
        {
            (begin + 2, inside)
        }
        _ => (begin + 1, rest),
    };
    if first == b"for" && (finite(header) || collection(file, offset, header)) {
        return Some(BOUNDED);
    }
    if !matches!(first, b"while" | b"for") {
        return None;
    }
    let mut parts = header.split(|&v| v == b";");
    let start = parts.next()?;
    let check = parts.next();
    let test = check.unwrap_or(start);
    let [name, compare, limit] = test else {
        return None;
    };
    if !number(limit) {
        return None;
    }
    let sign = match *compare {
        b"<" | b"<=" => b"+",
        b">" | b">=" => b"-",
        _ => return None,
    };
    let counter = Counter { name, sign };
    let has_step = if check.is_some() {
        let update = parts.next()?;
        if parts.next().is_some() || !counter.step(update) {
            return None;
        }
        true
    } else {
        false
    };
    let body = counter.body(file, block)?;
    if body + usize::from(has_step) != 1 {
        return None;
    }
    Some(if *limit == b"0" && *compare == b">" {
        SHRINKING
    } else {
        BOUNDED
    })
}

fn number(text: &[u8]) -> bool {
    !text.is_empty() && text.iter().all(u8::is_ascii_digit)
}

// A plain dotted receiver, with no preceding call, conditional or fallback.
fn receiver(tokens: &[TokenKind], words: &[&[u8]]) -> bool {
    words.len() % 2 == 1
        && words.iter().enumerate().all(|(i, &word)| {
            if i % 2 == 0 {
                tokens[i] == TokenKind::Name
            } else {
                word == b"."
            }
        })
}

// A channel receiver also has iter(). Require a visible collection type at
// the most recent mention and do not look back across a function boundary.
fn slice(file: &FileText<'_>, before: usize, name: &[u8]) -> bool {
    let words = &file.tokens;
    let text = |i: usize| {
        u32::try_from(i)
            .ok()
            .map_or(&b""[..], |p| words.text(p, file.text))
    };
    for i in (before.saturating_sub(256)..before).rev() {
        if matches!(text(i), b"fn" | b"}" | b"|") {
            break;
        }
        if text(i) == name {
            if i + 4 >= before {
                return false;
            }
            let init = (text(i + 1), text(i + 2), text(i + 3), text(i + 4));
            if matches!(init, (b"=", b"vec", b"!", b"[")) {
                let close = words.mate[i + 4] as usize;
                return i > 0 && text(i - 1) == b"let" && close < before && text(close + 1) == b";";
            }
            return matches!(
                init,
                (b":", b"&", b"[", _) | (b":", b"&", b"Vec", b"<") | (b":", b"Vec", b"<", _)
            );
        }
    }
    false
}

fn collection(file: &FileText<'_>, start: usize, header: &[&[u8]]) -> bool {
    let Some(i) = header
        .iter()
        .position(|w| matches!(*w, b"in" | b"range" | b"of"))
    else {
        return false;
    };
    let separator = header[i];
    let tail = &header[i + 1..];
    let paired = |at: usize, skip: usize| {
        file.tokens.mate[start + i + 1 + at] as usize == start + header.len() - 1 - skip
    };
    let simple =
        |receiver_words: &[&[u8]]| receiver(&file.tokens.kind[start + i + 1..], receiver_words);
    match file.language {
        SourceLanguage::Go => {
            separator == b"range"
                && matches!(
                    tail,
                    [b"[", b"]", .., b"}"]
                        | [.., b"[", b":", _, b"]"]
                        | [.., b"[", _, b":", b"]"]
                        | [.., b"[", _, b":", _, b"]"]
                        | [.., b"[", b":", b"]"]
                )
        }
        SourceLanguage::Python => {
            separator == b"in"
                && match tail {
                    [
                        base @ ..,
                        b".",
                        b"items" | b"splitlines" | b"keys" | b"values",
                        b"(",
                        b")",
                    ] => simple(base),
                    [b"reversed", b"(", b"range", b"(", .., b")", b")"] => {
                        paired(1, 0) && paired(3, 1)
                    }
                    _ => false,
                }
        }
        SourceLanguage::Rust => {
            separator == b"in"
                && match tail {
                    [name, b".", b"iter" | b"iter_mut", b"(", b")"]
                    | [
                        name,
                        b".",
                        b"iter" | b"iter_mut",
                        b"(",
                        b")",
                        b".",
                        b"enumerate",
                        b"(",
                        b")",
                    ] => slice(file, start, name),
                    [base @ .., b".", b"keys" | b"values", b"(", b")"] => simple(base),
                    _ => false,
                }
        }
        SourceLanguage::TypeScript | SourceLanguage::Script | SourceLanguage::JavaScript => {
            let binding = matches!(&header[..i], [b"const" | b"let" | b"var", _] | [_]);
            binding
                && !header.contains(&&b";"[..])
                && (separator == b"in"
                    || (matches!(
                        tail,
                        [
                            b"Object",
                            b".",
                            b"keys" | b"values" | b"entries" | b"getOwnPropertyNames",
                            b"(",
                            ..,
                            b")"
                        ]
                    ) && paired(3, 0)))
        }
    }
}

fn finite(words: &[&[u8]]) -> bool {
    match words {
        [_, b"in", b"range", b"(", args @ .., b")"] => {
            let mut parts = args.split(|&v| v == b",");
            let mut n = 0;
            let simple = parts.all(|arg| {
                n += 1;
                matches!(arg,[one] if number(one))
            });
            simple && (1..=3).contains(&n)
        }
        [_, b"in", a, b".." | b"..=", b] => number(a) && number(b),
        [_, b"in", b"[", items @ .., b"]"]
        | [b"let" | b"const" | b"var", _, b"of", b"[", items @ .., b"]"] => {
            let mut depth = 0_usize;
            for item in items {
                if *item == b"[" {
                    depth += 1;
                } else if *item == b"]" {
                    let Some(next) = depth.checked_sub(1) else {
                        return false;
                    };
                    depth = next;
                }
            }
            depth == 0
        }
        [.., b"range", limit] => number(limit),
        _ => false,
    }
}

struct Counter<'a> {
    name: &'a [u8],
    sign: &'a [u8],
}

impl Counter<'_> {
    fn step(&self, words: &[&[u8]]) -> bool {
        let positive = |n: &[u8]| number(n) && n.iter().any(|&v| v != b'0');
        let short = if self.sign == b"+" { b"++" } else { b"--" };
        let compound = if self.sign == b"+" { b"+=" } else { b"-=" };
        match words {
            [a, b] => (*a == self.name && *b == short) || (*b == self.name && *a == short),
            [a, op, n] => *a == self.name && *op == compound && positive(n),
            [a, b"=", b, op, n] => {
                *a == self.name && *b == self.name && *op == self.sign && positive(n)
            }
            _ => false,
        }
    }

    fn body(&self, file: &FileText<'_>, block: usize) -> Option<usize> {
        let nodes = &file.tree.nodes;
        let mut steps = 0;
        for child in children(nodes, block) {
            if nodes[child].kind == NodeKind::If {
                steps += self.choice(file, child)?;
            } else {
                steps += self.statement(file, child)?;
            }
        }
        Some(steps)
    }

    fn choice(&self, file: &FileText<'_>, choice: usize) -> Option<usize> {
        let nodes = &file.tree.nodes;
        let mut counts = Vec::new();
        for child in children(nodes, choice) {
            if nodes[child].kind != NodeKind::Block {
                if self.statement(file, child)? != 0 {
                    return None;
                }
                continue;
            }
            let mut steps = 0;
            for step in children(nodes, child) {
                steps += self.statement(file, step)?;
            }
            counts.push(steps);
        }
        match counts.as_slice() {
            [a, b] if a == b => Some(*a),
            [0] => Some(0),
            _ => None,
        }
    }

    fn statement(&self, file: &FileText<'_>, at: usize) -> Option<usize> {
        let nodes = &file.tree.nodes;
        let statement = nodes[at];
        let first = statement.token;
        let mut changes = false;
        for node in &nodes[at..=at + statement.size as usize] {
            if matches!(
                node.kind,
                NodeKind::Loop | NodeKind::Continue | NodeKind::Function | NodeKind::Try
            ) || (node.kind == NodeKind::Statement
                && file.tokens.text(node.token, file.text) == b"goto")
            {
                return None;
            }
            if node.kind == NodeKind::Closure {
                let end = nodes
                    .get(at + 1 + statement.size as usize)
                    .map_or(file.tokens.len(), |n| n.token as usize);
                let start = first as usize;
                if end <= start
                    || end - start > 256
                    || (first..first + u32::try_from(end - start).ok()?)
                        .any(|p| file.tokens.text(p, file.text) == self.name)
                {
                    return None;
                }
            }
            if matches!(node.kind, NodeKind::Assign | NodeKind::Define)
                && file.tokens.text(node.token, file.text) == self.name
            {
                changes = true;
            }
        }
        if !changes {
            return Some(0);
        }
        if statement.kind != NodeKind::Statement {
            return None;
        }
        let mut words = Vec::new();
        for i in first..first + 6 {
            let text = file.tokens.text(i, file.text);
            if matches!(text, b";" | b"}" | b"")
                || file.tokens.kind.get(i as usize) == Some(&TokenKind::LineEnd)
            {
                break;
            }
            words.push(text);
        }
        self.step(&words).then_some(1)
    }
}
