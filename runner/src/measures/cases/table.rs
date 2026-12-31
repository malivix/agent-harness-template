//! Count missing state and event pairs in two-level decisions.
mod read;
use super::{
    Answers, Choices, Key, LineRange, MeasureId, NameId, Note, Place, Project, Reason,
    SourceLanguage, UNIT_NAME, Value, View, Work, changed, syntax,
};
use crate::engine::answer::{BaseValue, Rests, Sides};
pub(super) use read::read;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

pub(super) const ROW: MeasureId = MeasureId("state-event-table");
const TABLE: u16 = 20;
const GROUP: u16 = 21;
const STATE: u16 = 22;
const EVENT: u16 = 23;
const STATE_TYPE: u16 = 24;
const EVENT_TYPE: u16 = 25;
const ANSWER: u16 = 26;
const UNCERTAIN: u16 = 27;

fn axis(
    choices: &Choices,
    language: SourceLanguage,
    notes: &[Note],
    kind: u16,
    owner: u16,
) -> Result<Option<NameId>, Reason> {
    let mut name = None;
    for hint in notes
        .iter()
        .filter(|n| n.kind == owner)
        .filter_map(|n| n.name)
    {
        if name.replace(hint).is_some_and(|earlier| earlier != hint) {
            return Err(Reason::UnclearLink);
        }
    }
    let members = notes
        .iter()
        .filter(|n| n.kind == kind)
        .filter_map(|n| n.name);
    if name.is_none() {
        for n in members.clone() {
            if let Some(&ty) = choices.owners.get(&(language, n)) {
                name = Some(ty.ok_or(Reason::UnclearLink)?);
                break;
            }
        }
    }
    let Some(ty) = name else { return Ok(None) };
    let key = (language, ty);
    let Some(values) = choices.values.get(&key) else {
        return Ok(None);
    };
    if choices.ambiguous.contains(&key) || !members.into_iter().all(|n| values.contains(&n)) {
        return Err(Reason::UnclearLink);
    }
    Ok(Some(ty))
}

#[derive(Default)]
struct AnswersForState {
    all: bool,
    named: HashSet<NameId>,
}

#[derive(Default)]
struct Grid {
    pair: bool,
    named: HashMap<Option<NameId>, AnswersForState>,
}

// Refuse a product that cannot fit before it exhausts the whole unit.
fn product(work: &Work, steps: u64) -> Result<(), Reason> {
    if steps > work.left() {
        return Err(Reason::WorkLimit);
    }
    work.draw(steps)
}

impl Grid {
    fn group(&mut self, notes: &[Note], work: &Work) -> Result<(), Reason> {
        let mut states = Vec::new();
        let mut events = Vec::new();
        let mut pending = false;
        let mut all = false;
        for n in notes {
            match n.kind {
                STATE => states.push(n.name),
                ANSWER => {
                    all |= pending;
                    pending = true;
                }
                EVENT => {
                    pending = false;
                    events.push(n.name.ok_or(Reason::PartUnread)?);
                }
                UNCERTAIN => return Err(Reason::UnknownForm),
                _ => {}
            }
        }
        if states.is_empty() {
            states.push(None);
        }
        product(
            work,
            (states.len() as u64).saturating_mul(1 + events.len() as u64),
        )?;
        for state in states {
            let row = self.named.entry(state).or_default();
            row.all |= all || pending;
            row.named.extend(events.iter().copied());
        }
        Ok(())
    }

    fn answers(&self, state: NameId, event: NameId) -> bool {
        let covers = |row: &AnswersForState| row.all || row.named.contains(&event);
        // In a nested switch the outer default only applies when the state
        // was absent. In a match on a pair it can handle any remaining pair.
        let row = self.named.get(&Some(state));
        row.is_some_and(covers)
            || ((self.pair || row.is_none()) && self.named.get(&None).is_some_and(covers))
    }
}

#[derive(Hash, Eq, PartialEq)]
struct Site {
    path: Arc<Path>,
    owner: Option<NameId>,
    state: Key,
    event: NameId,
    occurrence: usize,
}

struct Matrix {
    site: Site,
    line: u32,
    states: Arc<HashSet<NameId>>,
    events: Arc<HashSet<NameId>>,
    grid: Grid,
}

impl Matrix {
    fn location(&self) -> (&Path, u32, Option<NameId>) {
        (&self.site.path, self.line, self.site.owner)
    }

    fn place(&self, project: &Project, at_location: usize) -> Place {
        let place = Place::lines(&self.site.path, LineRange::one(self.line));
        let name = |id| project.name(id);
        let owner = self.site.owner.map(name);
        if at_location == 1 {
            return match owner {
                Some(owner) => place.named(owner),
                None => place,
            };
        }
        // Only add the axes and occurrence where the ordinary label collides.
        let label = format!(
            "{} ({}, {}) #{}",
            owner.unwrap_or_default(),
            name(self.site.state.1),
            name(self.site.event),
            self.site.occurrence + 1
        );
        place.named(label.trim_start())
    }

    fn missing(&self, state: NameId, event: NameId) -> bool {
        self.states.contains(&state)
            && self.events.contains(&event)
            && !self.grid.answers(state, event)
    }
    fn count(&self, old: &[Option<&Self>], work: &Work) -> Result<(u64, u64), Reason> {
        product(
            work,
            (self.states.len() as u64)
                .saturating_mul(self.events.len() as u64)
                .saturating_mul(1 + old.len() as u64),
        )?;
        let mut total = 0;
        let mut new = 0;
        self.states.iter().for_each(|&s| {
            self.events
                .iter()
                .filter(|&&e| !self.grid.answers(s, e))
                .for_each(|&e| {
                    total += 1;
                    if !old.iter().flatten().any(|prior| prior.missing(s, e)) {
                        new += 1;
                    }
                });
        });
        Ok((new, total))
    }
}

fn matrices(project: &Project, work: &Work) -> Result<Vec<Matrix>, Reason> {
    let choices = Choices::collect(project, work)?;
    let mut result = Vec::new();
    for record in project.records() {
        let Some(file) = super::product(project, record.file)? else {
            continue;
        };
        let mut counts = HashMap::<_, usize>::new();
        let notes = record.notes_of(UNIT_NAME);
        work.draw(1 + notes.len() as u64)?;
        for (i, note) in notes.iter().enumerate().filter(|(_, n)| n.kind == TABLE) {
            let rows = &notes[i + 1..];
            let end = rows
                .iter()
                .position(|n| n.kind == syntax::DECISION)
                .ok_or(Reason::PartUnread)?;
            let table = &rows[..end];
            let lang = record.language;
            let state = axis(&choices, lang, table, STATE, STATE_TYPE)?;
            let event = axis(&choices, lang, table, EVENT, EVENT_TYPE)?;
            let (state, event) = match (state, event) {
                (Some(s), Some(e)) => (s, e),
                (None, None) => continue,
                _ => return Err(Reason::UnclearLink),
            };
            if table.iter().any(|n| n.kind == UNCERTAIN) {
                return Err(Reason::UnknownForm);
            }
            let mut grid = Grid {
                pair: note.value != 0,
                ..Grid::default()
            };
            for group in table.split(|n| n.kind == GROUP).skip(1) {
                grid.group(group, work)?;
            }
            let count = counts.entry((note.name, state, event)).or_default();
            let site = Site {
                path: Arc::clone(&file.path),
                owner: note.name,
                state: (lang, state),
                event,
                occurrence: *count,
            };
            *count += 1;
            result.push(Matrix {
                site,
                line: note.line,
                states: Arc::clone(&choices.values[&(lang, state)]),
                events: Arc::clone(&choices.values[&(lang, event)]),
                grid,
            });
        }
    }
    Ok(result)
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let work = view.work();
    let moves: HashMap<_, _> = changed::moves(view.sources()).collect();
    let mut bases = Vec::new();
    for base in view.bases()? {
        let mut previous = matrices(base, work)?;
        for old in &mut previous {
            if let Some(new) = moves.get(old.site.path.as_ref()) {
                old.site.path = Arc::clone(new);
            }
        }
        bases.push(previous);
    }
    let index = bases
        .iter()
        .map(|prior| {
            prior
                .iter()
                .map(|m| (&m.site, m))
                .collect::<HashMap<_, _>>()
        })
        .collect::<Vec<_>>();
    out.looked(ROW, 0);
    let current = matrices(view.head(), work)?;
    work.draw(current.len() as u64)?;
    let mut locations = HashMap::new();
    for now in &current {
        *locations.entry(now.location()).or_insert(0_usize) += 1;
    }
    for now in &current {
        let old = index
            .iter()
            .map(|sites| sites.get(&now.site).copied())
            .collect::<Vec<_>>();
        work.draw(((now.states.len() + now.events.len()) as u64).saturating_mul(old.len() as u64))?;
        let same = |prior: &Matrix| prior.states == now.states && prior.events == now.events;
        if changed::change_of(view.sources(), &now.site.path).is_none()
            && old.iter().all(|m| m.is_some_and(same))
        {
            out.population(ROW, [0.0]);
            continue;
        }
        let (count, total) = now.count(&old, work)?;
        // Keep the actual totals on both sides. The limit asks whether any
        // specific pair has lost its answer, even when the totals are equal.
        let mut sides = Sides::head(Value::count(total));
        for before in old {
            sides.bases.push(if let Some(prior) = before {
                let (_, missing) = prior.count(&[], work)?;
                BaseValue::same(Value::count(missing))
            } else {
                BaseValue::Absent
            });
        }
        out.looked(ROW, 1);
        let place = now.place(view.head(), locations[&now.location()]);
        out.newly_missing(ROW, &place, count);
        out.explain(
            ROW,
            &place,
            format!(
                "{total} unanswered state and event {}, {count} new",
                if total == 1 { "pair" } else { "pairs" }
            ),
        );
        out.value(ROW, place, sides, Rests::OnScope);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::facts::FactSet;

    #[test]
    fn refusing_a_product_does_not_stop_other_checks() {
        let work = Work::new(0, None, FactSet::default());
        let mut grid = Grid::default();
        assert_eq!(grid.group(&[], &work), Err(Reason::WorkLimit));
        assert_eq!(work.stopped(), None);
    }
}
