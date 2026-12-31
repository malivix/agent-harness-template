//! How many named failures can still be distinguished at a public entry?
mod syntax;
use super::{
    Answers, FileText, FunctionFlags, HashMap, Link, MeasureId, NAME, NameId, Notes, Place,
    Project, Reason, RowRef, View, Visibility, Work, changed,
};
use crate::engine::answer::{Amount, BaseValue, Rests, Sides, Value};
use crate::engine::facts::{Note, SourceFile};
use crate::engine::{BitSet, Graph};
use crate::measures::shape::functions::{self, Old};
pub(super) use syntax::note;

pub(super) const ROW: MeasureId = MeasureId("error-collapse");

#[derive(Default)]
struct Kinds {
    ids: HashMap<NameId, u32>,
    names: Vec<NameId>,
}
impl Kinds {
    fn number(&mut self, name: NameId) -> Result<u32, Reason> {
        let next = u32::try_from(self.names.len()).map_err(|_size| Reason::TooLarge)?;
        Ok(*self.ids.entry(name).or_insert_with(|| {
            self.names.push(name);
            next
        }))
    }
}

#[derive(Default)]
struct Rules {
    patterns: Vec<u32>,
    mapping: HashMap<u32, u32>,
    fallback: Option<u32>,
    handlers: u32,
    opaque: bool,
    changed: bool,
    direct: Vec<u32>,
}

impl Rules {
    fn add(&mut self, n: &Note, kinds: &mut Kinds) -> Result<(), Reason> {
        match n.kind {
            syntax::RAISE => {
                if let Some(name) = n.name {
                    self.direct.push(kinds.number(name)?);
                }
            }
            syntax::HANDLER => self.handlers += 1,
            syntax::OPAQUE => self.opaque = true,
            syntax::PATTERN => {
                if let Some(name) = n.name {
                    self.patterns.push(kinds.number(name)?);
                }
            }
            syntax::REPLY => {
                let answer = kinds.number(n.name.ok_or(Reason::PartUnread)?)?;
                if self.patterns.is_empty() {
                    self.opaque |= self
                        .fallback
                        .replace(answer)
                        .is_some_and(|prior| prior != answer);
                }
                for kind in self.patterns.drain(..) {
                    self.opaque |= self
                        .mapping
                        .insert(kind, answer)
                        .is_some_and(|prior| prior != answer);
                }
            }
            _ => {}
        }
        Ok(())
    }
}

#[derive(Default)]
struct Flow {
    inputs: BitSet,
    outputs: BitSet,
    retry: BitSet,
    permanent: BitSet,
    uncertain: bool,
    touched: bool,
}

fn policy(name: &str) -> (bool, bool) {
    let name = name.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| name.contains(w));
    (
        has(&[
            "timeout",
            "timedout",
            "temporary",
            "transient",
            "unavailable",
            "busy",
            "deadline",
            "retry",
            "throttl",
        ]),
        has(&[
            "denied",
            "forbidden",
            "invalid",
            "unauthorized",
            "bad",
            "auth",
            "missing",
            "notfound",
            "permanent",
            "permission",
            "malformed",
            "rejected",
        ]),
    )
}

impl Flow {
    fn inherit(&mut self, source: &Self) {
        self.uncertain |= source.uncertain;
        self.touched |= source.touched;
        self.inputs.add_all(&source.inputs);
        self.outputs.add_all(&source.outputs);
        self.retry.add_all(&source.retry);
        self.permanent.add_all(&source.permanent);
    }

    fn result(&mut self, id: u32, (retry, permanent): (bool, bool)) {
        self.outputs.insert(id);
        if retry {
            self.retry.insert(id);
        }
        if permanent {
            self.permanent.insert(id);
        }
    }

    fn apply(&mut self, rules: &Rules, work: &Work) -> Result<(), Reason> {
        if rules.handlers == 0 {
            return Ok(());
        }
        if self.inputs.is_empty() {
            self.uncertain = true;
        }
        let prior = std::mem::take(&mut self.outputs);
        let retry = std::mem::take(&mut self.retry);
        let permanent = std::mem::take(&mut self.permanent);
        work.draw(prior.len())?;
        for id in prior.iter() {
            let result = rules
                .mapping
                .get(&id)
                .copied()
                .or(rules.fallback)
                .unwrap_or(id);
            self.result(result, (retry.contains(id), permanent.contains(id)));
        }
        Ok(())
    }

    fn score(&self) -> Score {
        let whole = self.inputs.len();
        let outputs = self.outputs.len();
        if self.uncertain || outputs > whole {
            return Score::Unknown;
        }
        if whole == 0 {
            return Score::Absent;
        }
        let mixed = whole > outputs && self.retry.iter().any(|id| self.permanent.contains(id));
        Score::Known {
            whole,
            outputs,
            mixed,
        }
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Score {
    Unknown,
    Absent,
    Known {
        whole: u64,
        outputs: u64,
        mixed: bool,
    },
}
fn share(whole: u64, outputs: u64) -> Value {
    Value::exact(Amount::Share {
        part: whole - outputs,
        whole,
    })
}

struct Entry {
    place: Place,
    score: Score,
    touched: bool,
}
type Entries = std::collections::BTreeMap<RowRef, Entry>;
struct Before {
    bases: Vec<BaseValue>,
    already_mixed: bool,
}
fn before(old: &[(&Project, Entries)], now: RowRef, file: &SourceFile) -> Before {
    let mut already_mixed = false;
    let mut bases = Vec::new();
    for (i, (project, entries)) in old.iter().enumerate() {
        let value = match functions::old(project, i, now, file) {
            Old::Absent => BaseValue::Absent,
            Old::Unknown => BaseValue::Unknown(Reason::PartUnread),
            Old::At(at, pair) => match entries.get(&at) {
                Some(Entry {
                    score: Score::Unknown,
                    ..
                }) => BaseValue::Unknown(Reason::UnclearLink),
                Some(Entry {
                    place,
                    score:
                        Score::Known {
                            whole,
                            outputs,
                            mixed,
                        },
                    ..
                }) => {
                    already_mixed |= *mixed;
                    BaseValue::Known {
                        value: share(*whole, *outputs),
                        pair,
                        path: place.path.clone(),
                    }
                }
                _ => BaseValue::Absent,
            },
        };
        bases.push(value);
    }
    Before {
        bases,
        already_mixed,
    }
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let work = view.work();
    let bases = functions::bases(view)?;
    let mut old = Vec::new();
    for base in bases {
        old.push((base, inspect(base, out, work, &[])?));
    }
    let entries = inspect(view.head(), out, work, bases)?;
    let mut examined = 0;
    for (at, entry) in entries {
        if !entry.touched || entry.score == Score::Absent {
            continue;
        }
        examined += 1;
        let place = entry.place;
        let Score::Known {
            whole,
            outputs,
            mixed,
        } = entry.score
        else {
            out.unknown(ROW, place.gap(Reason::UnclearLink));
            continue;
        };
        let file = view.sources().file(at.file).ok_or(Reason::PartUnread)?;
        let prior = before(&old, at, file);
        let mut text = format!(
            "{whole} distinct errors reach this function. Callers can distinguish {outputs}."
        );
        if mixed
            && !prior.already_mixed
            && !prior
                .bases
                .iter()
                .any(|b| matches!(b, BaseValue::Unknown(_)))
        {
            text.push_str(" Can the caller tell when to retry?");
        }
        out.explain(ROW, &place, text);
        out.value(
            ROW,
            place,
            Sides {
                head: share(whole, outputs),
                bases: prior.bases,
            },
            Rests::OnPlace,
        );
    }
    out.looked(ROW, examined);
    if view.all_files_available()
        && bases
            .iter()
            .chain(std::iter::once(view.head()))
            .all(|p| p.records().iter().all(|r| r.gaps.is_empty()))
    {
        out.weighed(ROW);
    }
    Ok(())
}

fn inspect(
    project: &Project,
    out: &Answers<'_>,
    work: &Work,
    bases: &[Project],
) -> Result<Entries, Reason> {
    let mut items = HashMap::new();
    let mut rules = Vec::new();
    let mut entries = Vec::new();
    let mut kinds = Kinds::default();
    for product in super::products(project) {
        let (path, record) = product?;
        if !out.reads(ROW, record.language) {
            continue;
        }
        work.draw((record.functions.len() + record.notes.len()) as u64)?;
        let file = project
            .sources()
            .file(record.file)
            .ok_or(Reason::PartUnread)?;
        let change = changed::change_of(project.sources(), path);
        let offset = rules.len();
        for (row, f) in (0u32..).zip(&record.functions) {
            let at = RowRef {
                file: record.file,
                row,
            };
            let idx = u32::try_from(rules.len()).map_err(|_size| Reason::TooLarge)?;
            items.insert(
                RowRef {
                    file: record.file,
                    row: f.item,
                },
                idx,
            );
            rules.push(Rules {
                // Removing an arm or reusing an existing reply can add no new line.
                changed: change.is_some_and(|c| c.touches(f.lines))
                    || bases.iter().enumerate().any(|(i, base)| {
                        match functions::old(base, i, at, file) {
                            Old::At(prior, _) => {
                                base.function(prior).is_some_and(|old| old.body != f.body)
                            }
                            Old::Absent => true,
                            Old::Unknown => false,
                        }
                    }),
                ..Rules::default()
            });
            if record.items[f.item as usize].visibility == Visibility::Public
                && !f.flags.has(FunctionFlags::TEST)
                && !f.flags.has(FunctionFlags::NO_BODY)
            {
                entries.push((
                    idx,
                    at,
                    Place::lines(path, f.lines).named(project.name(f.name)),
                ));
            }
        }
        for n in record
            .notes_of(NAME)
            .iter()
            .filter(|n| (syntax::RAISE..=syntax::HANDLER).contains(&n.kind))
        {
            rules
                .get_mut(offset + n.line as usize)
                .ok_or(Reason::PartUnread)?
                .add(n, &mut kinds)?;
        }
    }

    let edges = edges(project, work, out, &items, &mut rules)?;
    propagate(
        project,
        work,
        Network {
            edges,
            rules,
            kinds,
        },
        entries,
    )
}
fn edges(
    project: &Project,
    work: &Work,
    out: &Answers<'_>,
    items: &HashMap<RowRef, u32>,
    rules: &mut [Rules],
) -> Result<Vec<(u32, u32)>, Reason> {
    let links = project.links(work)?;
    let mut edges = Vec::new();
    for product in super::products(project) {
        let (_, record) = product?;
        if !out.reads(ROW, record.language) {
            continue;
        }
        let file = record.file;
        work.draw(record.calls.len() as u64)?;
        for (row, call) in (0..).zip(&record.calls) {
            let Some(owner) = call.function else { continue };
            let caller = items[&RowRef {
                file,
                row: record.functions[owner.row() as usize].item,
            }];
            match links.target(RowRef { file, row }) {
                Link::Certain(at) => {
                    if let Some(&target) = items.get(&at) {
                        edges.push((caller, target));
                    }
                }
                Link::Doubtful { .. } => rules[caller as usize].opaque = true,
                Link::Outside(_) | Link::Local | Link::Missing => {}
            }
        }
    }
    Ok(edges)
}

struct Network {
    edges: Vec<(u32, u32)>,
    rules: Vec<Rules>,
    kinds: Kinds,
}
fn propagate(
    project: &Project,
    work: &Work,
    network: Network,
    entries: Vec<(u32, RowRef, Place)>,
) -> Result<Entries, Reason> {
    let Network {
        edges,
        rules,
        kinds,
    } = network;
    // A recursive group has a single set of sources. Components are numbered
    // after their callees so each edge needs only one union.
    let count = u32::try_from(rules.len()).map_err(|_size| Reason::TooLarge)?;
    let groups = Graph::from_edges(count, &edges)?.components(work)?;
    let group = |idx: u32| groups.of[idx as usize] as usize;
    let mut members = vec![Vec::new(); groups.count as usize];
    let mut uses = vec![Vec::new(); groups.count as usize];
    for idx in 0..count {
        members[group(idx)].push(idx as usize);
    }
    for (from, to) in edges {
        if group(from) != group(to) {
            uses[group(from)].push(group(to));
        }
    }
    let words = (kinds.names.len() as u64).div_ceil(64);
    let mut flows = Vec::new();
    for (owners, targets) in members.into_iter().zip(uses) {
        let mut flow = Flow::default();
        work.draw((1 + targets.len() as u64) * words * 4)?;
        for target in targets {
            flow.inherit(&flows[target]);
        }
        for &idx in &owners {
            let rule = &rules[idx];
            flow.touched |= rule.changed;
            flow.uncertain |= rule.opaque || (owners.len() > 1 && rule.handlers > 0);
            for &id in &rule.direct {
                flow.inputs.insert(id);
                let (retry, permanent) = policy(project.name(kinds.names[id as usize]));
                flow.result(id, (retry, permanent));
            }
        }
        if let [idx] = owners.as_slice() {
            flow.apply(&rules[*idx], work)?;
        }
        flows.push(flow);
    }
    let mut results = Entries::new();
    for (idx, at, place) in entries {
        let flow = &flows[group(idx)];
        work.draw(words * 4)?;
        results.insert(
            at,
            Entry {
                place,
                score: flow.score(),
                touched: flow.touched,
            },
        );
    }
    Ok(results)
}
