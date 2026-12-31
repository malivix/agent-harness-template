//! Which newly read keys are reachable before a request arrives?
use super::{Answers, MeasureId, Reason, View, keys};
use crate::engine::answer::{BaseMatch, Finding, LineRange, Place};
use crate::engine::facts::{FunctionFlags, Link, NameId, PathClass, RowId, RowRef, SourceLanguage};
use crate::engine::{Project, Work};
use crate::measures::shape::functions;
use std::collections::{BTreeMap, HashMap, HashSet};

pub(super) const ROW: MeasureId = MeasureId("config-checked-early");
#[derive(Default)]
struct Startup {
    certain: HashSet<RowRef>,
    possible: HashSet<RowRef>,
}
#[derive(Default)]
struct Calls {
    roots: Vec<RowRef>,
    items: HashMap<RowRef, RowRef>,
    names: HashMap<NameId, Vec<RowRef>>,
    next: HashMap<RowRef, Vec<RowRef>>,
    doubtful: HashMap<RowRef, Vec<NameId>>,
}
fn start(name: &str, lang: SourceLanguage) -> bool {
    matches!(
        name,
        "main" | "startup" | "bootstrap" | "on_startup" | "onStartup"
    ) || (lang == SourceLanguage::Go && name == "init")
}
fn settings(name: &str) -> bool {
    name.ends_with("Settings") || name.ends_with("Config") || name.ends_with("Configuration")
}

impl Calls {
    fn gather(project: &Project, work: &Work) -> Result<Self, Reason> {
        let mut graph = Self::default();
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
            graph.roots.push(RowRef::top(file));
            for (row, f) in (0u32..).zip(&record.functions) {
                if f.flags.has(FunctionFlags::TEST) || f.flags.has(FunctionFlags::NO_BODY) {
                    continue;
                }
                let at = RowRef { file, row };
                graph.items.insert(RowRef { file, row: f.item }, at);
                graph.names.entry(f.name).or_default().push(at);
                let in_settings = f
                    .owner
                    .is_some_and(|id| settings(project.name(record.items[id.row() as usize].name)));
                if start(project.name(f.name), record.language) || in_settings {
                    graph.roots.push(at);
                }
            }
        }
        let links = project.links(work)?;
        for record in project.records() {
            let file = record.file;
            work.draw(1 + record.calls.len() as u64)?;
            for (row, call) in (0u32..).zip(&record.calls) {
                let source = RowRef {
                    file,
                    row: call.function.map_or(u32::MAX, RowId::row),
                };
                let name = call.callee.of(&record.callee_names).last().copied();
                graph.add(source, links.target(RowRef { file, row }), name);
            }
        }
        Ok(graph)
    }
    fn add(&mut self, source: RowRef, link: Link, name: Option<NameId>) {
        match link {
            Link::Certain(item) => {
                if let Some(&target) = self.items.get(&item) {
                    self.next.entry(source).or_default().push(target);
                }
            }
            Link::Doubtful { .. } | Link::Local | Link::Missing => {
                if let Some(name) = name {
                    self.doubtful.entry(source).or_default().push(name);
                }
            }
            Link::Outside(_) => {}
        }
    }
    fn reach(mut self, work: &Work) -> Result<Startup, Reason> {
        let mut result = Startup::default();
        let mut uncertain = Vec::new();
        while let Some(at) = self.roots.pop() {
            work.draw(1)?;
            if !result.certain.insert(at) {
                continue;
            }
            if let Some(targets) = self.next.remove(&at) {
                self.roots.extend(targets);
            }
            self.possible(at, &mut uncertain);
        }
        while let Some(at) = uncertain.pop() {
            work.draw(1)?;
            if result.certain.contains(&at) || !result.possible.insert(at) {
                continue;
            }
            if let Some(targets) = self.next.remove(&at) {
                uncertain.extend(targets);
            }
            self.possible(at, &mut uncertain);
        }
        Ok(result)
    }
    fn possible(&mut self, at: RowRef, todo: &mut Vec<RowRef>) {
        for name in self.doubtful.remove(&at).unwrap_or_default() {
            if let Some(targets) = self.names.remove(&name) {
                todo.extend(targets);
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Access {
    Late,
    Doubtful,
    Early,
}

#[derive(Default)]
struct NewKeys {
    reads: BTreeMap<NameId, (Access, Place)>,
    incomplete: bool,
    examined: u64,
}
impl NewKeys {
    fn collect(view: &View<'_>, out: &mut Answers<'_>) -> Result<Self, Reason> {
        let project = view.head();
        let work = view.work();
        let mut result = Self::default();
        let mut prior = HashSet::new();
        let bases = functions::bases(view)?;
        for record in bases.iter().flat_map(Project::records) {
            work.draw(1 + record.notes.len() as u64)?;
            for note in keys::sites(record) {
                if let Some(name) = note.name {
                    prior.insert(name);
                } else {
                    result.incomplete = true;
                }
            }
        }
        let graph = Calls::gather(project, work)?.reach(work)?;
        for record in project.records() {
            let file = project
                .sources()
                .file(record.file)
                .ok_or(Reason::PartUnread)?;
            work.draw(1 + record.notes.len() as u64)?;
            for n in keys::sites(record) {
                result.examined += 1;
                let place = Place::lines(&file.path, LineRange::one(n.line));
                let Some(name) = n.name else {
                    out.unknown(ROW, place.gap(Reason::UnknownForm));
                    result.incomplete = true;
                    continue;
                };
                if prior.contains(&name) {
                    continue;
                }
                let owner = keys::owner(record, n)?;
                let access = if keys::deferred(n) {
                    Access::Doubtful
                } else if graph.certain.contains(&owner) {
                    Access::Early
                } else if graph.possible.contains(&owner) {
                    Access::Doubtful
                } else {
                    Access::Late
                };
                let item = result.reads.entry(name).or_insert((access, place));
                item.0 = item.0.max(access);
            }
        }
        Ok(result)
    }
}
pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let new = NewKeys::collect(view, out)?;
    let whole = new.reads.len() as u64;
    let part = new
        .reads
        .values()
        .filter(|(access, _)| *access == Access::Early)
        .count() as u64;
    let mut known = !new.incomplete;
    let bases = view.bases()?;
    let read = |project: &Project| project.records().iter().all(|r| r.gaps.is_empty());
    let complete = view.all_files_available() && read(view.head()) && bases.iter().all(read);
    for (name, (access, place)) in new.reads {
        if access == Access::Doubtful || new.incomplete || !complete {
            out.unknown(ROW, place.gap(Reason::UnclearLink));
            known = false;
        } else if access == Access::Late {
            let key = view.head().name(name);
            let mut finding = Finding::new(
                place,
                format!(
                    "The new key `{key}` is read outside startup. Check it before serving requests."
                ),
            );
            finding.at_base = vec![BaseMatch::NotThere; bases.len()];
            out.finding(ROW, finding);
        }
    }
    if complete {
        out.weighed(ROW);
        if known && whole > 0 {
            out.startup(ROW, part, whole);
        }
    }
    out.looked(ROW, new.examined);
    Ok(())
}
