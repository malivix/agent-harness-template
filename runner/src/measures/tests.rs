//! The unit `tests`. Its rows stand in `measures/tests.toml`.
//!
//! One pass over the tokens of a file with test code gives the tests, their checks and their skips.
//! All rows use it. It knows checks by their words and not by their types.

mod added;
pub(super) use added::{Added, added, expected_positions};
mod facts;
mod heirs;
mod knows;
mod per_test;
mod quarantine;
mod reader;
mod strict;
mod unchecked;
mod weakened;
mod words;

use super::{Answers, MeasureId, Unit, UnitName, View};
use crate::engine::Notes;
use crate::engine::answer::{Gap, Reason};
use crate::engine::facts::FileText;

const NAME: &str = "tests";

/// The unit.
pub(super) const UNIT: Tests = Tests;

/// Says what the tests of a project check.
#[derive(Clone, Copy, Debug)]
pub(super) struct Tests;

/// One row: its name and its answer.
type Answer = fn(&View<'_>, &mut Answers<'_>) -> Result<(), Reason>;

const ROWS: &[(MeasureId, Answer)] = &[
    (weakened::ROW, weakened::answer),
    (unchecked::ROW, unchecked::answer),
    (knows::ROW, knows::answer),
    (quarantine::ROW, |view, out| {
        quarantine::answer(view, out, crate::clock::now())
    }),
    (per_test::ROW, per_test::answer),
];

impl Unit for Tests {
    fn name(&self) -> UnitName {
        UnitName(NAME)
    }

    fn read(&self, file: &FileText<'_>, notes: &mut Notes<'_>) -> Result<(), Reason> {
        facts::note(file, notes)
    }

    fn run(&self, view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
        for &(row, answer) in ROWS {
            if out.is_due(row)
                && let Err(reason) = answer(view, out)
            {
                out.unknown(row, Gap::whole(reason));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod proof;

/// Keep the declaration and only the calls made directly in its body.
pub(super) fn note_tests(
    file: &FileText<'_>,
    notes: &mut Notes<'_>,
    test: u16,
    direct: u16,
) -> Result<(), Reason> {
    use crate::engine::facts::{NodeKind, SideSet};
    use std::collections::HashMap;
    if !file.file.side.has(SideSet::HEAD) {
        return Ok(());
    }
    let mut cases = HashMap::new();
    for block in reader::blocks(file, reader::Detail::Short) {
        if block.role == reader::Role::Test && !block.name.is_empty() {
            let start = file
                .tokens
                .start
                .get(block.span.0 as usize)
                .ok_or(Reason::PartUnread)?;
            let line = file.tokens.line_of(*start);
            notes.add(test, line, None, 0)?;
            cases.insert(block.span.0, (block.span.1, line));
        }
    }
    if cases.is_empty() {
        return Ok(());
    }
    let tree = &file.tree;
    let mut bodies = HashMap::new();
    for f in &tree.functions {
        if let Some(&(last, line)) = cases.get(&f.span.first)
            && last == f.span.last
        {
            bodies.insert(f.node.0, line);
        }
    }
    // A script test owns its callback, not every closure in the call.
    let mut callbacks = HashMap::new();
    let mut calls = HashMap::new();
    for (row, call) in (0u32..).zip(&tree.calls) {
        calls.insert(call.node.0, row);
        let names = call.callee.of(&tree.segments);
        if let Some(&(end, line)) = names.first().and_then(|at| cases.get(at))
            && let Some(arg) = call.arguments.of(&tree.arguments).get(1)
            && arg.value.last < end
        {
            callbacks.insert(arg.value, line);
        }
    }
    for c in &tree.closures {
        if let Some(&line) = callbacks.get(&c.span) {
            bodies.insert(c.node.0, line);
        }
    }
    let mut scopes = Vec::new();
    for (at, node) in (0u32..).zip(&tree.nodes) {
        while matches!(scopes.last(), Some(&(end,_)) if end < at) {
            scopes.pop();
        }
        if matches!(node.kind, NodeKind::Function | NodeKind::Closure) {
            scopes.push((at + node.size, at));
        } else if let Some(&(_, owner)) = scopes.last()
            && let Some(&line) = bodies.get(&owner)
            && let Some(&row) = calls.get(&at)
        {
            notes.add(direct, line, None, i64::from(row))?;
        }
    }
    Ok(())
}

/// Test titles and the functions the tests call. A script test can be an
/// anonymous callback, so it need not have an entry in the function list.
pub(super) fn script_tests<'a>(
    file: &'a FileText<'a>,
) -> impl Iterator<Item = (String, impl Iterator<Item = &'a str>)> {
    reader::blocks(file, reader::Detail::Bodies)
        .into_iter()
        .filter(|block| block.role == reader::Role::Test && !block.name.is_empty())
        .map(|block| (block.name, block.uses.into_keys()))
}
