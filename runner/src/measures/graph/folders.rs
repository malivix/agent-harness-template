//! Modularity at the existing folder boundaries. For each distinct directed
//! import count two endpoints, including both directions of a reciprocal pair.
use super::{side::Side, twins::Twins};
use crate::engine::answer::{Amount, BaseValue, Gap, PairKind, Place, Reason, Rests, Sides, Value};
use crate::engine::{Project, Work};
use crate::measures::{Answers, MeasureId, View};
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

pub(super) const ROW: MeasureId = MeasureId("modularity-turbomq");

struct Folder<'a> {
    path: &'a Path,
    members: Vec<u32>,
    inside: u32,
    degree: u32,
}

impl Folder<'_> {
    fn share(&self) -> Option<Value> {
        (self.degree > 0).then(|| {
            Value::exact(Amount::Share {
                part: u64::from(self.inside),
                whole: u64::from(self.degree),
            })
        })
    }
}

struct Groups<'a> {
    side: Side<'a>,
    folders: Vec<Folder<'a>>,
    by_path: HashMap<&'a Path, usize>,
    by_module: Vec<usize>,
    q: f64,
    turbo: f64,
}

impl<'a> Groups<'a> {
    fn new(project: &'a Project, work: &Work) -> Result<Self, Reason> {
        let side = Side::resolved(project, work)?;
        work.draw(1 + u64::from(side.count()) * 3 + side.edges.len() as u64)?;
        let graph = side.graph()?;
        let mut by_path = HashMap::new();
        let mut by_module = vec![0; side.count() as usize];
        let mut folders = Vec::new();
        for module in side.modules() {
            let path = side
                .path(module)
                .ok_or(Reason::PartUnread)?
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or(Path::new("."));
            let index = *by_path.entry(path).or_insert_with(|| {
                folders.push(Folder {
                    path,
                    members: Vec::new(),
                    inside: 0,
                    degree: 0,
                });
                folders.len() - 1
            });
            folders[index].members.push(module);
            by_module[module as usize] = index;
        }
        let mut ends = 0u32;
        for from in side.modules() {
            let a = by_module[from as usize];
            for &to in graph.targets(from) {
                ends = ends.checked_add(2).ok_or(Reason::TooLarge)?;
                let b = by_module[to as usize];
                folders[a].degree += 1;
                folders[b].degree += 1;
                if a == b {
                    folders[a].inside += 2;
                }
            }
        }
        if ends == 0 {
            return Err(Reason::Undefined);
        }
        let mut q = 0.0;
        let mut turbo = 0.0;
        for f in folders.iter().filter(|f| f.degree > 0) {
            let fraction = f64::from(f.degree) / f64::from(ends);
            q += f64::from(f.inside) / f64::from(ends) - fraction * fraction;
            turbo += f64::from(f.inside) / f64::from(f.degree);
        }
        Ok(Self {
            side,
            folders,
            by_path,
            by_module,
            q,
            turbo,
        })
    }

    fn before(&self, folder: &Folder<'_>, twins: &Twins) -> BaseValue {
        if let Some(&index) = self.by_path.get(folder.path) {
            return self.folders[index]
                .share()
                .map_or(BaseValue::Unknown(Reason::Undefined), BaseValue::same);
        }
        let mut origins = folder
            .members
            .iter()
            .filter_map(|&m| twins.of(m))
            .map(|m| self.by_module[m as usize]);
        let Some(old) = origins.next() else {
            return BaseValue::Absent;
        };
        if origins.any(|other| other != old) {
            return BaseValue::Unknown(Reason::UnclearLink);
        }
        let previous = &self.folders[old];
        previous
            .share()
            .map_or(BaseValue::Unknown(Reason::Undefined), |value| {
                BaseValue::Known {
                    value,
                    pair: PairKind::Guessed,
                    path: Some(Arc::from(previous.path)),
                }
            })
    }
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Gap> {
    view.remaining(|view| {
        let old = view.bases()?;
        if old.is_empty() {
            return Err(Reason::NoMergeBase);
        }
        let head = Groups::new(view.head(), view.work())?;
        let mut comparisons = Vec::new();
        for base in old {
            let groups = Groups::new(base, view.work())?;
            view.work()
                .draw(1 + u64::from(head.side.count()) * 3 + u64::from(groups.side.count()))?;
            let twins = Twins::new(&head.side, &groups.side, view.sources());
            comparisons.push((groups, twins));
        }
        out.looked(ROW, head.folders.len() as u64);
        for (name, amount) in [("Q", head.q), ("TurboMQ", head.turbo)] {
            let place = Place::project().named(name);
            let bases = comparisons
                .iter()
                .map(|(g, _)| {
                    BaseValue::same(Value::exact(Amount::Number(if name == "Q" {
                        g.q
                    } else {
                        g.turbo
                    })))
                })
                .collect();
            out.informational(ROW, &place);
            out.value(
                ROW,
                place,
                Sides {
                    head: Value::exact(Amount::Number(amount)),
                    bases,
                },
                Rests::OnScope,
            );
        }
        for folder in &head.folders {
            let Some(value) = folder.share() else {
                continue;
            };
            let place = Place {
                path: Some(Arc::from(folder.path)),
                ..Place::project()
            }
            .named("inside share");
            let bases = comparisons
                .iter()
                .map(|(g, twins)| g.before(folder, twins))
                .collect();
            out.value(ROW, place, Sides { head: value, bases }, Rests::OnScope);
        }
        Ok(())
    })
    .map_err(Gap::whole)
}
