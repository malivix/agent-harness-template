//! Offline comparisons of the project's declared service model.
use super::{Answers, MeasureId, Unit, UnitName, View};
use crate::config::declared::Service;
use crate::engine::{
    BitSet, Graph, Work,
    answer::{LineRange, Place, Reason},
    facts::SideSet,
};
use std::{collections::HashMap, path::Path, sync::Arc};

mod availability;
mod cuts;
mod cycles;
mod neighbors;
mod ownership;
mod pairs;
mod price;
mod retries;
mod slack;
#[cfg(test)]
mod tests;

pub(super) const UNIT: Services = Services;
#[derive(Debug)]
pub(super) struct Services;

type Answer = fn(&View<'_>, &mut Answers<'_>) -> Read<()>;
const OTHER_ROWS: &[(MeasureId, Answer)] = &[
    (cycles::ROW, cycles::answer),
    (slack::ROW, slack::answer),
    (retries::ROW, retries::answer),
    (availability::ROW, availability::answer),
    (cuts::ROW, cuts::answer),
    (price::ROW, price::answer),
];

impl Unit for Services {
    fn name(&self) -> UnitName {
        UnitName("services")
    }
    fn builds(&self, row: MeasureId) -> bool {
        row == neighbors::ROW || OTHER_ROWS.iter().any(|&(id, _)| id == row)
    }
    fn run(&self, view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
        out.answer_due(&[neighbors::ROW], |a| neighbors::answer(view, a));
        for &(row, answer) in OTHER_ROWS {
            out.answer_due(&[row], |a| view.remaining(|v| answer(v, a)));
        }
        Ok(())
    }
}

type Read<T> = Result<T, Reason>;

fn snapshots<T: Default>(
    view: &View<'_>,
    out: &mut Answers<'_>,
    read: fn(&View<'_>, &mut Answers<'_>, SideSet) -> Read<T>,
) -> Read<Vec<T>> {
    let mut before = Vec::new();
    for (i, d) in view.base_declared()?.iter().enumerate() {
        before.push(if d.services.is_empty() {
            T::default()
        } else {
            read(view, out, SideSet::base(i))?
        });
    }
    Ok(before)
}

#[derive(Clone, Copy)]
enum Edges {
    All,
    Waiting,
}

#[derive(serde::Deserialize)]
struct Source {
    #[serde(default)]
    service: Vec<toml::Spanned<Service>>,
}

struct Model {
    side: SideSet,
    path: Arc<Path>,
    lines: Vec<u32>,
    by_name: HashMap<String, u32>,
    services: Vec<Service>,
}

impl Model {
    /// Read the graph at this revision. Policy such as limits still comes
    /// from the merged settings, which preserve the earlier requirements.
    fn read(view: &View<'_>, out: &mut Answers<'_>, row: MeasureId, side: SideSet) -> Read<Self> {
        // Validate the full settings, including sections this projection
        // does not use, before taking any numbers from the source.
        view.declared()?;
        let path = Path::new("harness/declared.toml");
        view.work().draw(view.sources().files.len() as u64)?;
        let files = view.indexed_files(side);
        let &(id, file) = files.get(path).ok_or(Reason::NothingDeclared)?;
        if file.hidden {
            return Err(Reason::HiddenByGit);
        }
        out.inspected(row, side, id);
        let text = view.read_text(file)?;
        let source: Source = toml::from_str(&text).map_err(|_syntax| Reason::UnknownForm)?;
        if source.service.is_empty() {
            return Err(Reason::NothingDeclared);
        }
        let mut lines = Vec::new();
        let mut by_name = HashMap::new();
        let mut services = Vec::new();
        let mut line = 1u32;
        let mut cursor = 0;
        for (number, item) in (0u32..).zip(source.service) {
            let start = item.span().start;
            let block = text.get(cursor..start).ok_or(Reason::UnknownForm)?;
            let added = block.matches('\n').count();
            line = line
                .checked_add(u32::try_from(added).map_err(|_size| Reason::TooLarge)?)
                .ok_or(Reason::TooLarge)?;
            cursor = start;
            let service = item.into_inner();
            let name = &service.name;
            if name.is_empty()
                || name.len() > 128
                || !name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-'))
                || by_name.insert(name.clone(), number).is_some()
            {
                return Err(Reason::UnknownForm);
            }
            lines.push(line);
            services.push(service);
        }
        Ok(Self {
            side,
            path: Arc::clone(&file.path),
            lines,
            by_name,
            services,
        })
    }
    fn site(&self, id: u32, label: &str) -> Place {
        let name = &self.services[id as usize].name;
        Place::lines(&self.path, LineRange::one(self.lines[id as usize]))
            .named(&format!("{name} {label}"))
    }
    fn required(&self, work: &Work, include: fn(&Service) -> bool) -> Read<(Graph, BitSet)> {
        let mut edges = Vec::new();
        let mut missing = BitSet::default();
        for (i, s) in (0u32..).zip(&self.services) {
            work.draw(1 + s.calls.len() as u64)?;
            if !include(s) {
                continue;
            }
            for call in s.calls.iter().filter(|c| !c.optional) {
                let Some(&j) = self.by_name.get(&call.to) else {
                    missing.insert(i);
                    continue;
                };
                if include(&self.services[j as usize]) {
                    edges.push((i, j));
                }
            }
        }
        let count = u32::try_from(self.services.len()).map_err(|_size| Reason::TooLarge)?;
        Ok((Graph::from_edges(count, &edges)?, missing))
    }
    fn graph(&self, work: &Work, edges_to_read: Edges) -> Read<Graph> {
        let count = u32::try_from(self.services.len()).map_err(|_size| Reason::TooLarge)?;
        let mut edges = Vec::new();
        for (i, s) in (0u32..).zip(&self.services) {
            work.draw(1 + s.calls.len() as u64)?;
            for call in &s.calls {
                if matches!(edges_to_read, Edges::Waiting) && call.asynchronous {
                    continue;
                }
                let &dest = self.by_name.get(&call.to).ok_or(Reason::UnknownForm)?;
                if i != dest {
                    edges.push((i, dest));
                }
            }
        }
        Graph::from_edges(count, &edges)
    }
}
