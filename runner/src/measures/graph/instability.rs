//! Martin's package measures. Count a directed link between two different
//! directories once, regardless of how many files and imports realize it.
mod counts;
use super::{side::Side, twins::Twins};
use crate::engine::Project;
use crate::engine::answer::{BaseValue, Gap, PairKind, Place, Reason, Rests, Sides, Value};
use crate::measures::{Answers, MeasureId, View};
use counts::{Counts, Metric};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

pub(super) const ROW: MeasureId = MeasureId("instability-distance");

struct Package {
    path: Arc<Path>,
    members: Vec<u32>,
    counts: Counts,
}
struct Network<'a> {
    side: Side<'a>,
    by_path: HashMap<&'a Path, usize>,
    of_module: Vec<usize>,
    packages: Vec<Package>,
    links: HashSet<(usize, usize)>,
    imports: Vec<(usize, usize, Place)>,
}
impl<'a> Network<'a> {
    fn new(project: &'a Project, view: &View<'_>) -> Result<Self, Reason> {
        let side = Side::resolved(project, view.work())?;
        view.work()
            .draw(1 + u64::from(side.count()) * 4 + side.edges.len() as u64 * 3)?;
        let mut packages = Vec::new();
        let mut by_path = HashMap::new();
        let mut of_module = vec![0; side.count() as usize];
        for module in side.modules() {
            let file = side.file(module).ok_or(Reason::PartUnread)?;
            let dir = file
                .path
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or(Path::new("."));
            let id = *by_path.entry(dir).or_insert_with(|| {
                packages.push(Package {
                    path: Arc::from(dir),
                    members: Vec::new(),
                    counts: Counts::default(),
                });
                packages.len() - 1
            });
            packages[id].members.push(module);
            of_module[module as usize] = id;
        }
        for file in side.records() {
            if let Some(module) = side.module(file.file) {
                packages[of_module[module as usize]]
                    .counts
                    .add_types(project, file, view)?;
            }
        }
        let mut links = HashSet::new();
        let mut imports = Vec::new();
        for &edge in &side.edges {
            let from = of_module[edge.from as usize];
            let to = of_module[edge.to as usize];
            if from == to || !links.insert((from, to)) {
                continue;
            }
            packages[from].counts.leaves()?;
            packages[to].counts.enters()?;
            imports.push((from, to, side.line(edge)));
        }
        Ok(Self {
            side,
            by_path,
            of_module,
            packages,
            links,
            imports,
        })
    }

    fn origins(&self, head: &Self, view: &View<'_>) -> Vec<Origin> {
        let twins = Twins::new(&head.side, &self.side, view.sources());
        head.packages
            .iter()
            .map(|p| {
                if let Some(&id) = self.by_path.get(&*p.path) {
                    return Origin::Same(id);
                }
                let mut ids = p
                    .members
                    .iter()
                    .filter_map(|&m| twins.of(m))
                    .map(|m| self.of_module[m as usize]);
                let Some(first) = ids.next() else {
                    return Origin::New;
                };
                if ids.all(|id| id == first) {
                    Origin::Moved(first)
                } else {
                    Origin::Mixed
                }
            })
            .collect()
    }
}
#[derive(Clone, Copy)]
enum Origin {
    New,
    Same(usize),
    Moved(usize),
    Mixed,
}
struct Before<'a> {
    data: Network<'a>,
    origins: Vec<Origin>,
}
impl Before<'_> {
    fn value(&self, index: usize, metric: Metric) -> BaseValue {
        let origin = self.origins[index];
        let id = match origin {
            Origin::New => return BaseValue::Absent,
            Origin::Mixed => return BaseValue::Unknown(Reason::UnclearLink),
            Origin::Same(id) | Origin::Moved(id) => id,
        };
        let package = &self.data.packages[id];
        let Some(value) = package.counts.value(metric) else {
            return BaseValue::Unknown(Reason::Undefined);
        };
        if matches!(origin, Origin::Moved(_)) {
            BaseValue::Known {
                value,
                pair: PairKind::Guessed,
                path: Some(Arc::clone(&package.path)),
            }
        } else {
            BaseValue::same(value)
        }
    }

    /// A renamed or mixed package is too uncertain to claim a new dependency.
    fn absent(&self, from: usize, to: usize) -> Option<bool> {
        match (self.origins[from], self.origins[to]) {
            (Origin::New, _) | (_, Origin::New) => Some(true),
            (Origin::Same(a), Origin::Same(b)) => Some(!self.data.links.contains(&(a, b))),
            _ => None,
        }
    }
}

fn measures(head: &Network<'_>, bases: &[Before<'_>], out: &mut Answers<'_>) {
    for (id, package) in head.packages.iter().enumerate() {
        let mut missing = false;
        for metric in [Metric::Instability, Metric::Abstractness, Metric::Distance] {
            let Some(value) = package.counts.value(metric) else {
                missing = true;
                continue;
            };
            let place = Place {
                path: Some(Arc::clone(&package.path)),
                ..Place::project()
            }
            .named(metric.name());
            let bases = bases.iter().map(|base| base.value(id, metric)).collect();
            out.informational(ROW, &place);
            out.value(ROW, place, Sides { head: value, bases }, Rests::OnScope);
        }
        if missing {
            out.unresolved_item(ROW, Gap::file(&package.path, Reason::Undefined));
        }
    }
}
fn hints(head: &Network<'_>, bases: &[Before<'_>], out: &mut Answers<'_>) {
    for &(from, to, ref line) in &head.imports {
        let a = &head.packages[from];
        let b = &head.packages[to];
        if !a.counts.more_stable_than(b.counts) {
            continue;
        }
        let mut unknown = false;
        let existing = bases.iter().any(|base| {
            if let Some(absent) = base.absent(from, to) {
                !absent
            } else {
                unknown = true;
                false
            }
        });
        if existing {
            continue;
        }
        if unknown {
            out.unresolved_item(ROW, Gap::file(&a.path, Reason::UnclearLink));
            continue;
        }
        let place = line
            .clone()
            .named(&format!("{} -> {}", a.path.display(), b.path.display()));
        let sides = Sides {
            head: Value::count(1),
            bases: vec![BaseValue::Absent; bases.len()],
        };
        out.explain(
            ROW,
            &place,
            format!(
                "New dependency on a less stable package. Instability rises from {} to {}.",
                a.counts.ratio(),
                b.counts.ratio()
            ),
        );
        out.value(ROW, place, sides, Rests::OnScope);
    }
}
pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Gap> {
    view.remaining(|view| {
        let old = view.bases()?;
        if old.is_empty() {
            return Err(Reason::NoMergeBase);
        }
        let head = Network::new(view.head(), view)?;
        let mut bases = Vec::new();
        for project in old {
            let data = Network::new(project, view)?;
            view.work().draw(
                1 + u64::from(head.side.count()) * 6
                    + u64::from(data.side.count())
                    + head.links.len() as u64,
            )?;
            let origins = data.origins(&head, view);
            bases.push(Before { data, origins });
        }
        out.looked(ROW, head.packages.len() as u64);
        measures(&head, &bases, out);
        hints(&head, &bases, out);
        Ok(())
    })
    .map_err(Gap::whole)
}
