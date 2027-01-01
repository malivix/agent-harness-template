//! Repeated early returns in private calculations.
mod pattern;
use super::{
    Answers, REPEAT, View, slice,
    tramp::{Param, Targets},
};
use crate::engine::answer::{BaseMatch, Finding, PairKind, Place, Reason};
use crate::engine::facts::{KeptFunction, Link, RowRef, Visibility};
use crate::engine::{FlowGraph, Project, Work};
use crate::measures::is_changed;
use crate::measures::shape::functions::{Old, bases, old};
use pattern::{Rule, guards};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Hash, PartialEq, Eq)]
struct Key {
    parameter: Param,
    rule: Rule,
}

type Arguments = HashMap<(u32, u32), Result<Option<Param>, Reason>>;

#[derive(Default)]
struct Index {
    // Calls, not just distinct functions. A caller can call twice.
    total: HashMap<RowRef, usize>,
    checked: HashMap<Key, usize>,
    candidates: Vec<Key>,
    known: HashSet<Key>,
    doubtful: HashSet<RowRef>,
    available: HashSet<RowRef>,
    custom_length: HashSet<crate::engine::facts::FileId>,
}

fn dominators(flow: &FlowGraph, work: &Work) -> Result<Vec<usize>, Reason> {
    let n = flow.blocks.len();
    let last = n.checked_sub(1).ok_or(Reason::UnknownForm)?;
    work.draw((6 * n + 3 * flow.edges.len()) as u64)?;
    let mut reversed = vec![Vec::new(); n];
    for edge in &flow.edges {
        reversed[last - edge.to as usize].push(last - edge.from as usize);
    }
    let parents = slice::parents(&reversed, work)?;
    Ok(parents.into_iter().rev().map(|p| last - p).collect())
}

fn dominates(parents: &[usize], guard: u32, at: u32, work: &Work) -> Result<bool, Reason> {
    let mut here = at as usize;
    while here != guard as usize {
        work.draw(1)?;
        let parent = parents[here];
        if parent == here {
            return Ok(false);
        }
        here = parent;
    }
    Ok(true)
}

impl Index {
    fn build(project: &Project, work: &Work) -> Result<Self, Reason> {
        let targets = Targets::new(project, work)?;
        let links = project.links(work)?;
        let mut this = Self::default();
        let mut functions = project.kept(work)?.iter().peekable();
        this.custom_length = pattern::custom_lengths(project, work)?;
        for r in project.records() {
            let args = targets.arguments(project, r, work)?;
            work.draw(1 + r.calls.len() as u64)?;
            for (row, call) in (0u32..).zip(&r.calls) {
                let Link::Certain(item) = links.target(RowRef { file: r.file, row }) else {
                    continue;
                };
                *this.total.entry(item).or_default() += 1;
                if call.function.is_none() {
                    this.doubtful.insert(item);
                }
            }
            while let Some(f) = functions.next_if(|f| f.row.file == r.file) {
                this.available.insert(f.row);
                this.inspect(project, f, &args, work)?;
            }
        }
        this.known.extend(this.candidates.iter().cloned());
        Ok(this)
    }

    // A name can also escape as a value in the same function that calls it.
    fn references(
        &mut self,
        project: &Project,
        f: &KeptFunction,
        calls: &[u32],
        work: &Work,
    ) -> Result<(), Reason> {
        let links = project.links(work)?;
        work.draw((f.tokens.len() + calls.len()) as u64)?;
        let mut mentions = HashMap::new();
        for (i, &kind) in f.tokens.kind.iter().enumerate() {
            if kind == crate::engine::facts::TokenKind::Name {
                *mentions.entry(f.tokens.value[i]).or_insert(0_usize) += 1;
            }
        }
        let mut direct = std::collections::BTreeMap::new();
        for &row in calls {
            if let Link::Certain(item) = links.target(RowRef {
                file: f.row.file,
                row,
            }) {
                *direct.entry(item).or_insert(0_usize) += 1;
            }
        }
        for (item, count) in direct {
            let target = project.item(item).ok_or(Reason::PartUnread)?;
            if mentions.get(&target.name.number()) != Some(&count) {
                self.doubtful.insert(item);
            }
        }
        Ok(())
    }

    fn inspect(
        &mut self,
        project: &Project,
        f: &KeptFunction,
        args: &Arguments,
        work: &Work,
    ) -> Result<(), Reason> {
        let at = f.row;
        let fun = project.function(at).ok_or(Reason::PartUnread)?;
        let Some(item) = project.item(RowRef {
            file: at.file,
            row: fun.item,
        }) else {
            return Err(Reason::PartUnread);
        };
        let links = project.links(work)?;
        let calls = links.calls_of(at);
        if !calls.is_empty() {
            self.references(project, f, calls, work)?;
        }
        let private =
            item.visibility != Visibility::Public && !item.is_local && fun.owner.is_none();
        if (!private || fun.parameters.is_empty()) && calls.is_empty() {
            return Ok(());
        }
        let uses = project.def_use(at, work)?;
        let rules = guards(f, uses, &self.custom_length, work)?;
        if private {
            for rule in rules.iter().filter(|r| r.first) {
                if uses
                    .definitions
                    .iter()
                    .any(|d| d.is_parameter && d.variable == rule.variable)
                {
                    self.candidates.push(Key {
                        parameter: Param {
                            owner: at,
                            name: rule.name,
                        },
                        rule: rule.rule.clone(),
                    });
                }
            }
        }
        if calls.is_empty() || rules.is_empty() {
            return Ok(());
        }
        let parents = dominators(project.flow(at, work)?, work)?;
        let mut counted = HashSet::new();
        for read in &uses.reads {
            let Some(&Ok(Some(target))) = args.get(&(at.row, read.token)) else {
                continue;
            };
            if read.is_captured {
                continue;
            }
            work.draw(rules.len() as u64)?;
            for g in &rules {
                if g.variable != read.variable
                    || read.token < g.end
                    || !dominates(&parents, g.block, read.block, work)?
                    || !g.unchanged(f, read.token, work)?
                {
                    continue;
                }
                let key = Key {
                    parameter: target,
                    rule: g.rule.clone(),
                };
                if counted.insert((read.token, key.clone())) {
                    *self.checked.entry(key).or_default() += 1;
                }
            }
        }
        Ok(())
    }

    fn verdict(&self, project: &Project, key: &Key, work: &Work) -> Result<usize, Reason> {
        let owner = key.parameter.owner;
        let f = project.function(owner).ok_or(Reason::PartUnread)?;
        let item = RowRef {
            file: owner.file,
            row: f.item,
        };
        let uses = project.uses(work)?;
        let (users, certainty) = uses.users(item).ok_or(Reason::UnclearLink)?;
        let calls = project.links(work)?.callers(item);
        if !certainty.is_clear() || self.doubtful.contains(&item) {
            return Err(Reason::UnclearLink);
        }
        work.draw(certainty.certain + calls.len() as u64)?;
        let direct: HashSet<_> = calls.iter().copied().collect();
        if users.into_iter().any(|u| !direct.contains(&u)) || !direct.is_subset(&self.available) {
            return Err(Reason::UnclearLink);
        }
        let total = self.total.get(&item).copied().unwrap_or_default();
        let checked = self.checked.get(key).copied().unwrap_or_default();
        Ok(if total == checked { total } else { 0 })
    }
}

fn previous(
    base: &Project,
    prior: &Index,
    old: &Old,
    current: &Key,
    work: &Work,
) -> Result<bool, Reason> {
    let owner = match old {
        Old::Absent => return Ok(false),
        Old::Unknown | Old::At(_, PairKind::Guessed) => return Err(Reason::PartUnread),
        Old::At(owner, _) => *owner,
    };
    if !prior.available.contains(&owner) {
        return Err(Reason::PartUnread);
    }
    let before = Key {
        parameter: Param {
            owner,
            ..current.parameter
        },
        rule: current.rule.clone(),
    };
    work.draw(1)?;
    if !prior.known.contains(&before) {
        return Ok(false);
    }
    prior.verdict(base, &before, work).map(|total| total > 0)
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let earlier = bases(view)?;
    let work = view.work();
    let head = view.head();
    // A missing file may hide a caller. The usual presence check can
    // survive missing files, but here every caller must be known.
    if !super::complete(view, earlier) {
        return Err(Reason::PartUnread);
    }
    let current = Index::build(head, work)?;
    let before = earlier
        .iter()
        .map(|base| Index::build(base, work))
        .collect::<Result<Vec<_>, _>>()?;
    let mut examined = 0;
    for f in head.records() {
        let file = head.sources().file(f.file).ok_or(Reason::PartUnread)?;
        if is_changed(file) && file.class.may_get_finding() {
            examined += f.functions.len() as u64;
        }
    }
    // Each private helper checks all known users and all its calls,
    // including unresolved references in functions outside the sample.
    out.weighed(REPEAT);
    out.looked(REPEAT, examined);
    for key in &current.candidates {
        let at = key.parameter.owner;
        let file = head.sources().file(at.file).ok_or(Reason::PartUnread)?;
        if !is_changed(file) || !file.class.may_get_finding() {
            continue;
        }
        let f = head.function(at).ok_or(Reason::PartUnread)?;
        let place = Place::lines(&file.path, f.lines).named(head.name(f.name));
        let n = match current.verdict(head, key, work) {
            Err(why) => {
                out.unknown(REPEAT, place.gap(why));
                continue;
            }
            Ok(0) => continue,
            Ok(n) => n,
        };
        let noun = if n == 1 { "call" } else { "calls" };
        let mut hit = Finding::new(
            place,
            format!(
                "The same condition appears before each call ({n} {noun}). Is the repetition intentional?"
            ),
        );
        for (i, (base, index)) in earlier.iter().zip(&before).enumerate() {
            let prior = old(base, i, at, file);
            let result = previous(base, index, &prior, key, work);
            hit.at_base.push(match result {
                Ok(known) => BaseMatch::from(known),
                Err(why) => BaseMatch::NotKnown(hit.place.gap(why)),
            });
        }
        out.finding(REPEAT, hit);
    }
    Ok(())
}
