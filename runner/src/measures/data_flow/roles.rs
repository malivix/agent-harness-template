//! A parameter has the strongest of the roles its local uses demonstrate.
use super::{MeasureId, Metric};
use crate::engine::answer::{Amount, Reason, Value};
use crate::engine::facts::{
    KeptFunction, Node, NodeKind, Operator, RowRef, SourceLanguage, TokenKind,
};
use crate::engine::{Project, Work};
use std::collections::BTreeMap;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Role {
    Unused,
    Forwarded,
    Needed,
    Modified,
    Control,
}

#[derive(Default)]
pub(super) struct Roles {
    needed: u32,
    modified: u32,
    control: u32,
    forwarded: u32,
}
impl Metric for Roles {
    fn value(&self, _row: MeasureId) -> Value {
        let weight = f64::from(self.needed)
            + 2. * f64::from(self.modified)
            + 3. * f64::from(self.control)
            + 0.5 * f64::from(self.forwarded);
        Value::exact(Amount::Number(weight.sqrt()))
    }
    fn detail(&self, _row: MeasureId) -> Option<String> {
        Some(format!(
            "{} needed, {} modified, {} control, {} forwarded",
            self.needed, self.modified, self.control, self.forwarded
        ))
    }
}

pub(super) fn count(project: &Project, row: RowRef, work: &Work) -> Result<Roles, Reason> {
    let f = super::function(project, row, work)?;
    let uses = project.def_use(row, work)?;
    work.draw(
        8 * f.tokens.kind.len() as u64
            + 6 * f.nodes.len() as u64
            + (uses.definitions.len() + uses.reads.len()) as u64,
    )?;
    let mut roles = BTreeMap::new();
    for d in &uses.definitions {
        if d.is_parameter {
            roles.insert(d.variable, Role::Unused);
        } else if let Some(role) = roles.get_mut(&d.variable) {
            *role = Role::Modified;
        }
    }
    if roles.is_empty() {
        return Ok(Roles::default());
    }
    let control = decisions(f)?;
    let mut forwarded = vec![false; f.tokens.kind.len()];
    for &token in &f.single_arguments {
        // Interpolations in a string also have a read on a single token.
        let at = token as usize;
        // Go's argument span ends before a variadic expansion.
        let spread = f.language == SourceLanguage::Go
            && f.tokens.kind.get(at + 1) == Some(&TokenKind::Operator)
            && Operator::from_code(f.tokens.value[at + 1]) == Some(Operator::Ellipsis);
        forwarded[at] =
            !spread && matches!(f.tokens.kind[at], TokenKind::Name | TokenKind::Keyword);
    }
    for read in &uses.reads {
        let Some(role) = roles.get_mut(&read.variable) else {
            continue;
        };
        if read.is_captured {
            return Err(Reason::UnknownForm);
        }
        let token = read.token as usize;
        let found = if control[token] {
            Role::Control
        } else if forwarded[token] {
            Role::Forwarded
        } else {
            Role::Needed
        };
        *role = (*role).max(found);
    }
    let mut counts = Roles::default();
    for role in roles.into_values() {
        match role {
            Role::Control => counts.control += 1,
            Role::Modified => counts.modified += 1,
            Role::Needed => counts.needed += 1,
            Role::Forwarded => counts.forwarded += 1,
            Role::Unused => {}
        }
    }
    Ok(counts)
}

/// A one-expression function has a condition node for the body. A
/// ternary has three, of which only one actually controls the choice.
fn decisions(f: &KeptFunction) -> Result<Vec<bool>, Reason> {
    use NodeKind as K;
    let mut tested = vec![false; f.tokens.kind.len()];
    let ends = f.node_ends();
    let mut parents = Vec::new();
    let mut covered = 0;
    for (i, node) in f.nodes.iter().enumerate() {
        while parents.last().is_some_and(|&(end, _)| end <= i) {
            parents.pop();
        }
        if node.kind == K::Condition
            && let Some(&(_, parent)) = parents.last()
        {
            let condition = matches!(parent, K::If | K::Loop | K::Switch | K::Arm | K::Handler)
                || (parent == K::Ternary && node.has(Node::TESTED));
            if condition && node.token >= covered {
                let first =
                    if f.language == SourceLanguage::Go && matches!(parent, K::If | K::Switch) {
                        go_test(f, node.token as usize, ends[i] as usize)
                    } else {
                        node.token as usize
                    };
                tested
                    .get_mut(first..ends[i] as usize)
                    .ok_or(Reason::UnknownForm)?
                    .fill(true);
                covered = ends[i];
            }
        }
        parents.push((i + 1 + node.size as usize, node.kind));
    }
    Ok(tested)
}

/// A Go header may start with a statement. Skip a separator inside
/// brackets, for example in the body of an inline function.
fn go_test(f: &KeptFunction, first: usize, end: usize) -> usize {
    let tokens = &f.tokens;
    let mut at = first;
    while at < end && at < tokens.kind.len() {
        if tokens.kind[at] == TokenKind::LineEnd
            || (tokens.kind[at] == TokenKind::Operator
                && Operator::from_code(tokens.value[at]) == Some(Operator::Semicolon))
        {
            return at + 1;
        }
        let close = tokens.mate[at] as usize;
        at = if close > at && close < end {
            close + 1
        } else {
            at + 1
        };
    }
    first
}
