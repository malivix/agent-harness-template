//! Direct early returns on a value or its length.
use crate::engine::answer::Reason;
use crate::engine::facts::{FileId, SourceLanguage};
use crate::engine::facts::{KeptFunction, NameId, NodeKind, TokenKind};
use crate::engine::{DefUse, Project, Work};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub(super) struct Rule {
    form: &'static str,
    comparison: String,
    number: String,
}

pub(super) struct Guard {
    pub(super) name: NameId,
    pub(super) variable: u32,
    pub(super) rule: Rule,
    pub(super) block: u32,
    pub(super) first: bool,
    pub(super) end: u32,
}

fn argument(words: &[&[u8]]) -> Option<(&'static str, usize)> {
    match words {
        [_] => Some(("value", 0)),
        [b"len", b"(", _, b")"] => Some(("len", 2)),
        [_, b".", b"length"] => Some(("length", 0)),
        [_, b".", b"len", b"(", b")"] => Some(("len()", 0)),
        _ => None,
    }
}

fn simple(words: &[&[u8]]) -> Option<(Rule, usize)> {
    let (form, index, op, n) = match words {
        [_, b".", b"is_empty", b"(", b")"] => ("is_empty", 0, "", ""),
        [b"not", _] => ("not", 1, "", ""),
        [lhs @ .., op, n]
            if matches!(
                *op,
                b"==" | b"===" | b"!=" | b"!==" | b"<" | b">" | b"<=" | b">="
            ) && !n.is_empty()
                && n.len() <= u128::MAX.ilog10() as usize + 1
                && n.iter().all(u8::is_ascii_digit) =>
        {
            let (tag, i) = argument(lhs)?;
            (
                tag,
                i,
                std::str::from_utf8(op).ok()?,
                std::str::from_utf8(n).ok()?,
            )
        }
        _ => return None,
    };
    Some((
        Rule {
            form,
            comparison: op.to_owned(),
            number: n.to_owned(),
        },
        index,
    ))
}

fn condition(f: &KeptFunction, i: usize) -> Option<(Rule, u32, u32)> {
    let nodes = &f.nodes;
    let test = nodes.get(i + 1)?;
    if test.kind != NodeKind::Condition {
        return None;
    }
    let block = i + 2 + test.size as usize;
    let body = nodes.get(block)?;
    let ret = nodes.get(block + 1)?;
    if body.kind != NodeKind::Block || ret.kind != NodeKind::Return || body.size != 1 + ret.size {
        return None;
    }
    let mut first = test.token;
    let mut end = body.token;
    if end <= first || end - first > 12 {
        return None;
    }
    while first < end
        && f.tokens.mate[first as usize] == end - 1
        && f.tokens.text(first, &f.text) == b"("
    {
        first += 1;
        end -= 1;
    }
    let words: Vec<_> = (first..end).map(|p| f.tokens.text(p, &f.text)).collect();
    let (rule, pos) = simple(&words)?;
    let token = first + u32::try_from(pos).ok()?;
    (f.tokens.kind[token as usize] == TokenKind::Name).then_some((
        rule,
        token,
        u32::try_from(block + 1).ok()?,
    ))
}

pub(super) fn guards(
    f: &KeptFunction,
    uses: &DefUse,
    custom: &HashSet<FileId>,
    work: &Work,
) -> Result<Vec<Guard>, Reason> {
    work.draw(
        (f.tokens.len() + 4 * f.nodes.len() + uses.reads.len() + uses.definitions.len()) as u64,
    )?;
    let modified: HashSet<_> = uses
        .definitions
        .iter()
        .filter(|d| !d.is_parameter)
        .map(|d| d.variable)
        .collect();
    let reads: HashMap<_, _> = uses.reads.iter().map(|r| (r.token, r)).collect();
    let shadows_len = uses
        .definitions
        .iter()
        .any(|d| f.tokens.text(d.token, &f.text) == b"len");
    let ends = f.node_ends();
    let mut guards = Vec::new();
    let mut skip = 1;
    for (i, node) in f.nodes.iter().enumerate().skip(1) {
        if i < skip {
            continue;
        }
        if matches!(node.kind, NodeKind::Closure | NodeKind::Function) {
            skip = i + 1 + node.size as usize;
            continue;
        }
        if node.kind != NodeKind::If {
            continue;
        }
        let Some((rule, token, end)) = condition(f, i) else {
            continue;
        };
        let Some(r) = reads.get(&token) else { continue };
        if (rule.form == "len" && (custom.contains(&f.row.file) || shadows_len))
            || r.is_captured
            || modified.contains(&r.variable)
        {
            continue;
        }
        guards.push(Guard {
            name: r.name,
            variable: r.variable,
            rule,
            block: r.block,
            first: i == 2,
            end: ends[end as usize],
        });
    }
    Ok(guards)
}

impl Guard {
    pub(super) fn unchanged(
        &self,
        f: &KeptFunction,
        token: u32,
        work: &Work,
    ) -> Result<bool, Reason> {
        let end = if self.rule.form == "value" {
            token
        } else {
            u32::try_from(f.tokens.len()).map_err(|_size| Reason::TooLarge)?
        };
        work.draw(u64::from(end.saturating_sub(self.end)))?;
        // A second use may mutate the collection before the direct call.
        for at in self.end..end {
            if at != token
                && f.tokens.kind[at as usize] == TokenKind::Name
                && f.tokens.value[at as usize] == self.name.number()
            {
                return Ok(false);
            }
        }
        Ok(true)
    }
}

pub(super) fn custom_lengths(project: &Project, work: &Work) -> Result<HashSet<FileId>, Reason> {
    let mut files = HashSet::new();
    let mut packages = HashSet::new();
    let Some(len) = project.names().find("len") else {
        return Ok(files);
    };
    let directory = |id| {
        project
            .sources()
            .file(id)
            .and_then(|f| f.path.parent())
            .ok_or(Reason::PartUnread)
    };
    for r in project.records() {
        work.draw((1 + r.items.len() + r.import_names.len() + r.imports.len()) as u64)?;
        if r.items
            .iter()
            .any(|item| item.name == len && item.owner.is_none())
        {
            files.insert(r.file);
            if r.language == SourceLanguage::Go {
                packages.insert(directory(r.file)?);
            }
        }
        if r.import_names
            .iter()
            .any(|entry| entry.here == len || project.name(entry.name) == "*")
            || r.imports.iter().any(|entry| entry.here == Some(len))
        {
            files.insert(r.file);
        }
    }
    for r in project.records() {
        if r.language == SourceLanguage::Go && packages.contains(directory(r.file)?) {
            files.insert(r.file);
        }
    }
    Ok(files)
}
