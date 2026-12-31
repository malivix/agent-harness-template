//! Propagate commit and message operations to their callers once per operation.
use super::{Answers, FileText, MeasureId, NAME, Notes, Reason, View};
use crate::engine::answer::{BaseMatch, Finding, Gap, LineRange, Place};
use crate::engine::facts::{FunctionFlags, Link, NameId, PathClass, RowRef, SourceLanguage};
use crate::engine::{Graph, Project, Work};
use crate::measures::changed;
use std::collections::HashMap;
use std::{path::Path, sync::Arc};

pub(super) const ROW: MeasureId = MeasureId("split-effect");
const COMMIT: u16 = 1;
const SEND: u16 = 2;
const UNCERTAIN: u16 = 4;
const BOTH: u16 = COMMIT | SEND;

mod syntax;
pub(super) use syntax::note;

#[derive(Default)]
struct Network {
    items: HashMap<RowRef, u32>,
    rows: HashMap<RowRef, u32>,
    names: HashMap<(SourceLanguage, NameId), Option<u32>>,
    edges: Vec<(u32, u32)>,
    effects: Vec<u16>,
}
impl Network {
    fn connect(&mut self, caller: u32, item: RowRef) {
        if let Some(&next) = self.items.get(&item) {
            self.edges.push((caller, next));
        }
    }

    fn build(project: &Project, work: &Work) -> Result<Self, Reason> {
        let mut net = Self::default();
        for record in project.records() {
            let file = record.file;
            if project
                .sources()
                .file(file)
                .ok_or(Reason::PartUnread)?
                .class
                != PathClass::Product
            {
                continue;
            }
            work.draw(1 + record.functions.len() as u64)?;
            for (row, f) in (0u32..).zip(&record.functions) {
                if f.flags.has(FunctionFlags::TEST) || f.flags.has(FunctionFlags::NO_BODY) {
                    continue;
                }
                let at = u32::try_from(net.effects.len()).map_err(|_size| Reason::TooLarge)?;
                net.items.insert(RowRef { file, row: f.item }, at);
                net.rows.insert(RowRef { file, row }, at);
                net.names
                    .entry((record.language, f.name))
                    .and_modify(|unique| *unique = None)
                    .or_insert(Some(at));
                net.effects
                    .push(if f.flags.has(FunctionFlags::UNREAD_PART) {
                        UNCERTAIN
                    } else {
                        0
                    });
            }
        }
        let links = project.links(work)?;
        for record in project.records() {
            let file = record.file;
            let notes = record.notes_of(NAME);
            work.draw(1 + (record.calls.len() + notes.len()) as u64)?;
            let effects: HashMap<_, _> = notes.iter().map(|n| (n.line, n.kind)).collect();
            for (row, call) in (0u32..).zip(&record.calls) {
                let Some(&caller) = call.function.and_then(|id| {
                    net.rows.get(&RowRef {
                        file,
                        row: id.row(),
                    })
                }) else {
                    continue;
                };
                let target = links.target(RowRef { file, row });
                if let Link::Certain(item) = target {
                    net.connect(caller, item);
                    continue;
                }
                let names = call.callee.of(&record.callee_names);
                let effect = effects.get(&row).copied().unwrap_or_default();
                // A possible self-edge alone adds nothing to the caller.
                let local = names
                    .last()
                    .and_then(|&last| net.names.get(&(record.language, last)))
                    .is_some_and(|&unique| unique != Some(caller));
                let ambiguous = match target {
                    Link::Doubtful { .. } | Link::Local => local || effect != 0,
                    Link::Missing => local,
                    Link::Outside(_) | Link::Certain(_) => false,
                };
                net.effects[caller as usize] |= if ambiguous { UNCERTAIN } else { effect };
            }
        }
        Ok(net)
    }
    // Recursive functions share one set of effects. An edge within a cycle
    // must not make every member of that cycle disappear as an entry.
    fn entries(self, work: &Work) -> Result<HashMap<RowRef, (bool, u16)>, Reason> {
        let count = u32::try_from(self.effects.len()).map_err(|_size| Reason::TooLarge)?;
        let groups = Graph::from_edges(count, &self.edges)?.components(work)?;
        let group = |idx: u32| groups.of[idx as usize] as usize;
        let mut called = vec![false; groups.count as usize];
        let mut effects = vec![0; groups.count as usize];
        let mut uses = vec![Vec::new(); groups.count as usize];
        for (row, effect) in (0u32..).zip(self.effects) {
            effects[group(row)] |= effect;
        }
        for (from, to) in self.edges {
            if group(from) != group(to) {
                called[group(to)] = true;
                uses[group(from)].push(group(to));
            }
        }
        for (at, targets) in uses.into_iter().enumerate() {
            work.draw(1 + targets.len() as u64)?;
            for to in targets {
                effects[at] |= effects[to];
            }
        }
        Ok(self
            .rows
            .into_iter()
            .map(|(row, n)| (row, (called[group(n)], effects[group(n)])))
            .collect())
    }
}
type Key = (Arc<Path>, String, Option<String>);
#[derive(Default)]
struct Scan {
    hits: Vec<(Key, u32)>,
    open: Vec<(Key, Gap)>,
    examined: u64,
}
impl Scan {
    fn gather(view: &View<'_>, project: &Project) -> Result<Self, Reason> {
        let entries = Network::build(project, view.work())?.entries(view.work())?;
        let mut result = Self::default();
        for (file, record) in changed::changed(view, project) {
            if file.class != PathClass::Product {
                continue;
            }
            for (row, function) in (0u32..).zip(&record.functions) {
                view.work().draw(1)?;
                let at = RowRef {
                    file: record.file,
                    row,
                };
                let Some(&(called, flags)) = entries.get(&at) else {
                    continue;
                };
                if called && !function.flags.has(FunctionFlags::PUBLIC) {
                    continue;
                }
                result.examined += 1;
                if flags == 0 {
                    continue;
                }
                let name = project.name(function.name);
                let owner = function
                    .owner
                    .map(|id| project.name(record.items[id.index()].name).to_owned());
                let key = (Arc::clone(&file.path), name.to_owned(), owner);
                let line = function.lines.first;
                if flags & BOTH == BOTH {
                    result.hits.push((key, line));
                } else if flags & UNCERTAIN != 0 {
                    let gap =
                        Place::lines(&file.path, LineRange::one(line)).gap(Reason::UnclearLink);
                    result.open.push((key, gap));
                }
            }
        }
        Ok(result)
    }
}
fn complete(project: &Project) -> bool {
    project.settings().gaps.is_empty()
        && project.records().iter().all(|record| {
            record.gaps.is_empty()
                && record
                    .functions
                    .iter()
                    .all(|f| !f.flags.has(FunctionFlags::UNREAD_PART))
        })
}
pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let now = Scan::gather(view, view.head())?;
    let bases = view.bases()?;
    let moves: HashMap<_, _> = changed::moves(view.sources()).collect();
    let mut previous = Vec::new();
    for base in bases {
        let old = Scan::gather(view, base)?;
        let moved = |(path, name, owner): Key| {
            (
                moves.get(path.as_ref()).map_or(path, |new| Arc::clone(new)),
                name,
                owner,
            )
        };
        let mut pool = changed::Pool::new();
        for (key, _) in old.hits {
            pool.add(moved(key));
        }
        let open = old
            .open
            .into_iter()
            .map(|(key, gap)| (moved(key), gap))
            .collect::<HashMap<_, _>>();
        previous.push((pool, open));
    }
    out.looked(ROW, now.examined);
    for (_, gap) in now.open {
        out.unknown(ROW, gap);
    }
    for (key, line) in now.hits {
        let place = Place::lines(&key.0, LineRange::one(line)).named(&key.1);
        let message = "This function can commit a transaction and send a message. Check what happens if only one succeeds.";
        let mut hit = Finding::new(place, message);
        for (pool, open) in &mut previous {
            let at = match (pool.take(&key), open.get(&key)) {
                (BaseMatch::NotThere, Some(gap)) => BaseMatch::NotKnown(gap.clone()),
                (known, _) => known,
            };
            hit.at_base.push(at);
        }
        out.finding(ROW, hit);
    }
    if view.all_files_available() && complete(view.head()) && bases.iter().all(complete) {
        out.weighed(ROW);
    }
    Ok(())
}
