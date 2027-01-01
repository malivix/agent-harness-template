//! Decisions that affect which project calls run.
mod reduce;
use super::{Answers, DESIGN, MeasureId, View, flow_site::ranked};
use crate::engine::answer::{Reason, Value};
use crate::engine::facts::{
    FunctionFlags, ItemKind, KeptFunction, Link, Node, NodeKind, Operator, RowRef, SourceLanguage,
    TokenKind, Tokens,
};
use crate::engine::{FlowGraph, Project, Work};

struct Design(u64);
impl ranked::Metric for Design {
    fn value(&self, _row: MeasureId) -> Value {
        Value::count(self.0)
    }
    fn detail(&self, _row: MeasureId) -> Option<String> {
        None
    }
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let mut measured = 0;
    let mut integration = 1;
    ranked::observe(view, out, [DESIGN], count, |iv| {
        measured += 1;
        integration += iv.0 - 1;
    })?;
    let head = view.head();
    let mut complete =
        view.all_files_available() && head.settings().gaps.is_empty() && head.unkept().is_empty();
    let mut expected = 0;
    for record in head.records() {
        let file = head.sources().file(record.file).ok_or(Reason::PartUnread)?;
        if !file.class.may_get_finding() {
            continue;
        }
        view.work().draw(1 + record.functions.len() as u64)?;
        complete &= record.gaps.is_empty();
        expected += record
            .functions
            .iter()
            .filter(|f| !f.flags.has(FunctionFlags::NO_BODY))
            .count();
    }
    let note = if complete && measured == expected {
        format!("project S1 = {integration} across {measured} functions")
    } else {
        String::from("project S1 unknown (incomplete function set)")
    };
    out.explain_all(DESIGN, &note);
    Ok(())
}

fn count(project: &Project, row: RowRef, work: &Work) -> Result<Design, Reason> {
    let graph = project.flow(row, work)?;
    let calls = targets(project, row, graph, work)?;
    reduce::complexity(graph, &calls, work).map(Design)
}

// Both lists are in parser order within the function. Ignore nested
// functions, which have their own call list. Do not assign a call to a
// block by line alone, as both arms could be on the same line.
fn targets(
    project: &Project,
    row: RowRef,
    graph: &FlowGraph,
    work: &Work,
) -> Result<Vec<bool>, Reason> {
    let links = project.links(work)?;
    let mut sites = links.calls_of(row).iter();
    let mut calls = vec![false; graph.blocks.len()];
    let f = ranked::function(project, row, work)?;
    let record = project.record(row.file).ok_or(Reason::PartUnread)?;
    work.draw((f.nodes.len() + graph.blocks.len()) as u64)?;
    let mut blocks = None;
    let mut skip = 0;
    let mut deferred = 0..0;
    for (i, node) in f.nodes.iter().enumerate().skip(1) {
        if i < skip {
            continue;
        }
        if node.kind == NodeKind::Function {
            skip = i + 1 + node.size as usize;
            continue;
        }
        if node.kind == NodeKind::Closure && !deferred.contains(&i) {
            let end = i + 1 + node.size as usize;
            deferred = body_start(f, i, end)?..end;
        }
        if node.kind != NodeKind::Call {
            continue;
        }
        let &index = sites.next().ok_or(Reason::UnclearLink)?;
        let call = &record.calls[index as usize];
        let line = f.tokens.line_of(f.tokens.start[node.token as usize]);
        if call.line != f.first_line + line - 1 {
            return Err(Reason::UnclearLink);
        }
        // Consume its call record but do not execute a closure's body
        // in the block that creates the closure.
        if deferred.contains(&i) {
            continue;
        }
        let at = RowRef {
            file: row.file,
            row: index,
        };
        match links.target(at) {
            Link::Certain(to) => {
                let other = project.record(to.file).ok_or(Reason::PartUnread)?;
                if other.items[to.row as usize].kind != ItemKind::Function {
                    continue;
                }
            }
            Link::Outside(_) => continue,
            Link::Local | Link::Missing | Link::Doubtful { .. } => return Err(Reason::UnclearLink),
        }
        if blocks.is_none() {
            blocks = Some(graph.token_blocks(f.tokens.len(), work)?);
        }
        let token = invocation(&f.tokens, *node)?;
        let block = blocks
            .as_ref()
            .and_then(|b| b.get(token).copied().flatten())
            .ok_or(Reason::UnknownForm)?;
        calls[block as usize] = true;
    }
    if sites.next().is_some() {
        return Err(Reason::UnclearLink);
    }
    Ok(calls)
}

// In Python only the expression after the colon waits until invocation.
// The parameters are a statement inside the closure's condition node.
// Flow treats a closure as a single value, so it cannot place a choice
// between calls in the defaults.
fn body_start(f: &KeptFunction, i: usize, end: usize) -> Result<usize, Reason> {
    let params = i + 2;
    if f.language != SourceLanguage::Python
        || params >= end
        || f.nodes[params].kind != NodeKind::Statement
    {
        return Ok(i + 1);
    }
    let body = params + 1 + f.nodes[params].size as usize;
    let defaults = f.nodes.get(params + 1..body).ok_or(Reason::UnknownForm)?;
    if defaults
        .iter()
        .any(|node| !matches!(node.kind, NodeKind::Define | NodeKind::Call))
    {
        return Err(Reason::UnknownForm);
    }
    Ok(body)
}

// An argument can leave the function before the call, as in send(x?).
// Use the closing bracket after any nested control flow. A leaf call has
// no separate decision between the name and the invocation.
fn invocation(tokens: &Tokens, node: Node) -> Result<usize, Reason> {
    let name = node.token as usize;
    let open = name + 1;
    let op = (tokens.kind.get(open) == Some(&TokenKind::Operator))
        .then(|| Operator::from_code(tokens.value[open]))
        .flatten();
    match op {
        Some(Operator::ParenOpen) => Ok(tokens.mate[open] as usize),
        Some(Operator::OptionalDot) => Err(Reason::UnknownForm),
        _ if node.size == 0 => Ok(name),
        _ => Err(Reason::UnknownForm),
    }
}
