//! Which written value reaches which read.

mod definition;
mod name_read;
mod reaching;
mod variables;

pub use definition::Definition;
pub use name_read::NameRead;

use super::answer::Reason;
use super::facts::{KeptFunction, NodeKind};
use super::flow::{Act, Layout, WriteForm};
use super::{BitSet, FlowGraph, Work};
use reaching::{Writes, reaching};
use variables::{ScopeUse, Variables, variables};

/// Where names of a function are written and read.
///
/// The definitions that reach a block are one bit set for each block and never a list of pairs:
/// 2,000 flat `if` would give 4 million pairs.
///
/// - A name of a closure, a function inside or a comprehension is no local name of the function. Nor
///   is the name of a function that is declared inside.
/// - A write inside of a closure may happen or not, so it takes no other one away.
/// - So does a write in a value that can be left out, such as `a?.b(x = 1)`, and one in a `with` of
///   Python: what stands around it can end an error.
/// - Two scopes can use one name for two variables, so each write and read has the number of its
///   variable too.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DefUse {
    /// The writes, sorted by block and then in the order in which they run. Parameters are
    /// written in the entry.
    pub definitions: Vec<Definition>,
    /// The reads, in the same order.
    pub reads: Vec<NameRead>,
    /// For each block the definitions that reach its start, as positions in `definitions`.
    pub reaching: Vec<BitSet>,
}

/// Finds the writes and reads of `function` and what reaches what.
///
/// # Errors
///
/// [`Reason::WorkLimit`], [`Reason::Deadline`], or [`Reason::UnknownForm`] when `flow` is not the
/// graph of `function`.
pub fn def_use(flow: &FlowGraph, function: &KeptFunction, work: &Work) -> Result<DefUse, Reason> {
    solve(flow, function, work).map(|(uses, _)| uses)
}

impl FlowGraph {
    /// Block visits alone cannot establish whether an optional write ran.
    pub(crate) fn recorded_uses(
        &self,
        function: &KeptFunction,
        work: &Work,
    ) -> Result<DefUse, Reason> {
        let (uses, writes) = solve(self, function, work)?;
        if writes.iter().any(|w| !w.takes) || uses.reads.iter().any(|r| r.is_captured) {
            return Err(Reason::UnclearLink);
        }
        work.draw((function.tokens.len() + function.nodes.len()) as u64 * 3)?;
        let layout = Layout::new(function);
        let mut starts: Vec<_> = function
            .nodes
            .iter()
            .filter(|node| {
                matches!(
                    node.kind,
                    NodeKind::Statement | NodeKind::Return | NodeKind::Condition | NodeKind::Throw
                )
            })
            .map(|node| node.token)
            .collect();
        starts.sort_unstable();
        for r in &uses.reads {
            let at = starts.partition_point(|&start| start <= r.token);
            let first = starts[..at].last().copied().unwrap_or(0);
            work.draw(1 + u64::from(r.token - first))?;
            if layout.skips_read(r.token, first) {
                return Err(Reason::UnclearLink);
            }
        }
        Ok(uses)
    }
}

fn solve(
    flow: &FlowGraph,
    function: &KeptFunction,
    work: &Work,
) -> Result<(DefUse, Vec<Writes>), Reason> {
    if flow.function != function.row {
        return Err(Reason::UnknownForm);
    }
    let layout = Layout::new(function);
    work.draw(u64::from(layout.count()) * 3 + layout.nodes.len() as u64 * 3)?;
    let names = variables(function, &layout, &flow.writes);
    let mut finder = Finder {
        layout: &layout,
        names: &names,
        flow,
        made: DefUse::default(),
        writes: Vec::new(),
    };
    for &(variable, token) in &names.parameters {
        finder.define(0, token, variable, Taken::All);
        if let Some(own) = finder.made.definitions.last_mut() {
            own.is_parameter = true;
        }
    }
    for piece in &flow.pieces {
        match piece.act {
            Act::Tokens(first, last) => {
                for token in first..last {
                    finder.token(piece.block, token);
                }
            }
            Act::Write(row) => finder.write(piece.block, row as usize),
        }
    }
    let Finder {
        mut made, writes, ..
    } = finder;
    made.reaching = reaching(flow, &writes, names.names.len(), work)?;
    Ok((made, writes))
}

/// What a write takes away.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Taken {
    /// The earlier values of the variable.
    All,
    /// None: it may not happen, or it is one of the ways of `A(x) | B(x)`.
    None,
}

struct Finder<'a> {
    layout: &'a Layout<'a>,
    names: &'a Variables,
    flow: &'a FlowGraph,
    made: DefUse,
    writes: Vec<Writes>,
}

impl Finder<'_> {
    fn define(&mut self, block: u32, token: u32, variable: u32, taken: Taken) {
        self.made.definitions.push(Definition {
            name: self.names.names[variable as usize],
            variable,
            block,
            token,
            is_parameter: false,
        });
        self.writes.push(Writes {
            block,
            variable,
            takes: taken == Taken::All,
        });
    }

    fn write(&mut self, block: u32, row: usize) {
        let Some(variable) = self.names.written[row] else {
            return;
        };
        let all = &self.flow.writes;
        let own = all[row];
        // The writes of one pattern stand side by side.
        let before = all[..row].iter().zip(&self.names.written).rev();
        let mut before = before.take_while(|(other, _)| other.around == own.around);
        let is_other_way = own.form == WriteForm::OnMatch
            && before.any(|(other, name)| other.at == own.at && *name == Some(variable));
        let token = self.layout.nodes[own.node as usize].token;
        let taken = if is_other_way || own.is_unsure {
            Taken::None
        } else {
            Taken::All
        };
        self.define(block, token, variable, taken);
    }

    fn token(&mut self, block: u32, token: u32) {
        let own = self.names.uses[token as usize];
        if let Some(variable) = own.variable {
            if own.reads {
                self.read(block, token, variable);
            }
            if own.scope != ScopeUse::Direct && self.names.assigned.contains(&token) {
                self.define(block, token, variable, Taken::None);
            }
        }
        let silent = &self.names.silent;
        let first = silent.partition_point(|&(other, _)| other < token);
        for &(_, variable) in silent[first..]
            .iter()
            .take_while(|&&(other, _)| other == token)
        {
            self.read(block, token, variable);
        }
    }

    fn read(&mut self, block: u32, token: u32, variable: u32) {
        self.made.reads.push(NameRead {
            name: self.names.names[variable as usize],
            variable,
            block,
            token,
            is_captured: self.names.uses[token as usize].scope != ScopeUse::Direct,
        });
    }
}

impl DefUse {
    /// The definitions that the read at this position of `reads` can see, rising. A block never
    /// reads what it wrote before, so they are those that reach its start. For a captured read
    /// they are all of the variable, because nobody knows when it runs. The value of a comprehension
    /// that writes the name behind it counts as captured too.
    ///
    /// # Errors
    ///
    /// [`Reason::WorkLimit`] or [`Reason::Deadline`]. [`Reason::UnknownForm`] when there is no such
    /// read.
    pub fn definitions_of(&self, read: usize, work: &Work) -> Result<Vec<u32>, Reason> {
        work.draw(self.definitions.len() as u64)?;
        let read = self.reads.get(read).ok_or(Reason::UnknownForm)?;
        let reaching = self.reaching.get(read.block as usize);
        let reaching = reaching.ok_or(Reason::UnknownForm)?;
        let is_seen = |&(index, own): &(u32, &Definition)| {
            own.variable == read.variable && (read.is_captured || reaching.contains(index))
        };
        let seen = (0..).zip(&self.definitions).filter(is_seen);
        Ok(seen.map(|(index, _)| index).collect())
    }
}

#[cfg(test)]
mod tests;

impl FlowGraph {
    /// Token, direct assignment and whether a nested function uses a
    /// binding of the outer one. A field name alone is not a read.
    pub(crate) fn outer_names<const CLOSURES: bool>(
        &self,
        function: &KeptFunction,
        work: &Work,
    ) -> Result<Vec<(u32, bool, bool)>, Reason> {
        use super::facts::TokenKind;
        if self.function != function.row {
            return Err(Reason::UnknownForm);
        }
        work.draw((function.tokens.len() + function.nodes.len()) as u64 * 5)?;
        let layout = Layout::new(function);
        let names = variables(function, &layout, &self.writes);
        let mut outer = Vec::new();
        for token in 0..layout.count() {
            if layout.kind(token) != TokenKind::Name {
                continue;
            }
            let used = names.uses[token as usize];
            let assigned = names.assigned.contains(&token);
            let captured = CLOSURES && used.scope == ScopeUse::Captured;
            if (captured || (used.variable.is_none() && used.scope == ScopeUse::Direct))
                && (used.reads || assigned)
            {
                outer.push((token, assigned, captured && used.variable.is_some()));
            }
        }
        Ok(outer)
    }
}
