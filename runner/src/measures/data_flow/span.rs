//! Source intervals. Variable identity comes from the same resolver as the reads.
use super::{MeasureId, Metric};
use crate::engine::answer::{Amount, Reason, Value};
use crate::engine::facts::{KeptFunction, NodeKind, RowRef};
use crate::engine::{Project, Work};
use std::collections::HashMap;

#[derive(Default)]
pub(super) struct Span {
    statements: u32,
    total: f64,
    gap: f64,
    pairs: u32,
}

impl Metric for Span {
    fn value(&self, _row: MeasureId) -> Value {
        Value::exact(Amount::Number(self.total / f64::from(self.statements)))
    }
    fn detail(&self, _row: MeasureId) -> Option<String> {
        let noun = if self.statements == 1 {
            "statement"
        } else {
            "statements"
        };
        let gap = if self.pairs == 0 {
            "no repeated mentions".to_owned()
        } else {
            format!(
                "mean gap {}",
                Amount::Number(self.gap / f64::from(self.pairs))
            )
        };
        Some(format!("{} {noun}, {gap}", self.statements))
    }
}

pub(super) fn count(project: &Project, row: RowRef, work: &Work) -> Result<Span, Reason> {
    let kept = project.kept(work)?;
    let index = kept
        .binary_search_by_key(&row, |f| f.row)
        .map_err(|_insertion| Reason::PartUnread)?;
    let f = &kept[index];
    let uses = project.def_use(row, work)?;
    let n = f.tokens.kind.len();
    work.draw(
        4 * n as u64
            + f.nodes.len() as u64
            + 3 * (uses.definitions.len() + uses.reads.len()) as u64,
    )?;
    let starts = statements(f);
    let excluded = outside_body(f, work)?;
    let mut mentions = vec![Vec::new(); n];
    for d in &uses.definitions {
        if !d.is_parameter && !excluded[d.token as usize] {
            mentions[d.token as usize].push(d.variable);
        }
    }
    for read in &uses.reads {
        if excluded[read.token as usize] {
            continue;
        }
        if read.is_captured {
            return Err(Reason::UnknownForm);
        }
        mentions[read.token as usize].push(read.variable);
    }
    let mut last = HashMap::new();
    let mut span = Span::default();
    for (starts_here, names) in starts.into_iter().zip(mentions) {
        span.statements += u32::from(starts_here);
        for id in names {
            let at = span.statements;
            if at == 0 {
                return Err(Reason::UnknownForm);
            }
            match last.insert(id, at) {
                None => span.total += 1.,
                Some(old) if old != at => {
                    span.total += f64::from(at - old);
                    span.gap += f64::from(at - old - 1);
                    span.pairs += 1;
                }
                Some(_) => {}
            }
        }
    }
    if span.statements == 0 {
        return Err(Reason::UnknownForm);
    }
    Ok(span)
}

/// The parser gives the three parts of a ternary condition nodes of
/// their own. Those expressions still belong to one source statement.
fn statements(f: &KeptFunction) -> Vec<bool> {
    use NodeKind as K;
    let mut marker = vec![false; f.tokens.kind.len()];
    let body = f.nodes.get(1).map_or(0, |node| node.token);
    let mut skip = 1;
    for (i, node) in f.nodes.iter().enumerate().skip(1) {
        if i < skip || node.token < body {
            continue;
        }
        if matches!(node.kind, K::Function | K::Closure | K::Ternary) {
            skip = i + 1 + node.size as usize;
        } else if matches!(
            node.kind,
            K::Statement | K::Condition | K::Throw | K::Break | K::Continue
        ) || (node.kind == K::Return && !node.has(crate::engine::facts::Node::ON_ERROR))
        {
            marker[node.token as usize] = true;
        }
    }
    marker
}

/// Go synthesizes a statement for named results in the header. Nested
/// functions and closures have their own statements and local intervals.
fn outside_body(f: &KeptFunction, work: &Work) -> Result<Vec<bool>, Reason> {
    let mut excluded = vec![false; f.tokens.kind.len()];
    let first = f.nodes.get(1).ok_or(Reason::UnknownForm)?.token as usize;
    excluded[..first].fill(true);
    let mut ends = None;
    let mut skip = 1;
    for (i, node) in f.nodes.iter().enumerate().skip(1) {
        if i < skip || !matches!(node.kind, NodeKind::Function | NodeKind::Closure) {
            continue;
        }
        skip = i + 1 + node.size as usize;
        if ends.is_none() {
            work.draw(4 * f.tokens.kind.len() as u64 + 4 * f.nodes.len() as u64)?;
        }
        let end = ends.get_or_insert_with(|| f.node_ends())[i] as usize;
        excluded
            .get_mut(node.token as usize..end)
            .ok_or(Reason::UnknownForm)?
            .fill(true);
    }
    Ok(excluded)
}
