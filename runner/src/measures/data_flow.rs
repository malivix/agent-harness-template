//! Compare local reads with the writes that reach them.
mod blocks;
mod pairs;
#[cfg(test)]
mod role_tests;
mod roles;
mod span;
#[cfg(test)]
mod tests;

use super::flow_site;
use super::shape::functions::{bases, is_unchanged};
use super::{Answers, MeasureId, Unit, UnitName, View};
use crate::engine::answer::{Reason, Rests, Sides, Value};
use crate::engine::facts::{RowRef, SideSet};
use crate::engine::{Project, Work};
use pairs::{Counts, count};

pub(super) const UNIT: DataFlow = DataFlow;
const PAIRS: MeasureId = MeasureId("dep-degree");
const OUTSIDE: MeasureId = MeasureId("oviedo-data-flow");
const LIVE: MeasureId = MeasureId("live-variables-span");
const Q: MeasureId = MeasureId("chapin-q");
const ROWS: [MeasureId; 2] = [PAIRS, OUTSIDE];

#[derive(Clone, Copy, Debug)]
pub(super) struct DataFlow;
impl Unit for DataFlow {
    fn name(&self) -> UnitName {
        UnitName("data_flow")
    }
    fn builds(&self, row: MeasureId) -> bool {
        ROWS.contains(&row) || row == LIVE || row == Q
    }
    fn run(&self, view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
        out.answer_due(&ROWS, |out| {
            view.remaining(|local| answer(local, out, ROWS, count))
        });
        out.answer_due(&[LIVE], |out| {
            view.remaining(|local| answer(local, out, [LIVE], span::count))
        });
        out.answer_due(&[Q], |out| {
            view.remaining(|local| answer(local, out, [Q], roles::count))
        });
        Ok(())
    }
}

fn function<'a>(
    project: &'a Project,
    row: RowRef,
    work: &Work,
) -> Result<&'a crate::engine::facts::KeptFunction, Reason> {
    let kept = project.kept(work)?;
    let index = kept
        .binary_search_by_key(&row, |f| f.row)
        .map_err(|_insertion| Reason::PartUnread)?;
    Ok(&kept[index])
}

trait Metric {
    fn value(&self, row: MeasureId) -> Value;
    fn detail(&self, row: MeasureId) -> Option<String>;
}

impl Metric for Counts {
    fn value(&self, row: MeasureId) -> Value {
        Value::count(if row == PAIRS {
            self.pairs
        } else {
            self.outside
        })
    }
    fn detail(&self, row: MeasureId) -> Option<String> {
        if row != OUTSIDE {
            return None;
        }
        let noun = if self.outside == 1 {
            "definition"
        } else {
            "definitions"
        };
        Some(format!(
            "{} control flow edges, {} outside {noun}",
            self.edges, self.outside
        ))
    }
}

#[derive(Default)]
struct Rank {
    examined: u64,
    others: u64,
    lower: Vec<f64>,
    upper: Vec<f64>,
}

impl Rank {
    fn include(&mut self, site: &flow_site::Site<'_>, value: Option<f64>) {
        self.examined += 1;
        if site.sampled {
            self.lower.push(value.unwrap_or(0.));
            self.upper.push(value.unwrap_or(f64::INFINITY));
        }
    }

    fn finish(self, row: MeasureId, out: &mut Answers<'_>) {
        out.looked(row, self.examined);
        out.sample(row, self.lower, self.others);
        out.upper_population(row, self.upper);
    }
}

/// A missing file could contain any number of peers. Unlike a known
/// function with no count, we cannot give it just one slot in the sample.
fn check_files(view: &View<'_>, row: MeasureId, out: &mut Answers<'_>) -> Result<(), Reason> {
    use crate::engine::answer::Gap;
    let sources = view.sources();
    view.work().draw(sources.files.len() as u64)?;
    for (id, file) in sources.numbered() {
        if !file.side.has(SideSet::HEAD)
            || !file.class.may_get_finding()
            || !file.language.is_some_and(|lang| out.reads(row, lang))
        {
            continue;
        }
        match view.head().record(id) {
            Some(record) => {
                for gap in &record.gaps {
                    out.unknown(row, gap.clone());
                }
            }
            None => out.unknown(row, Gap::file(&file.path, Reason::PartUnread)),
        }
    }
    for (id, gap) in view.unread_files() {
        if let Some(file) = sources.file(*id)
            && file.side.has(SideSet::HEAD)
            && file.class.may_get_finding()
            && file.language.is_some_and(|lang| out.reads(row, lang))
        {
            out.unknown(row, gap.clone());
        }
    }
    Ok(())
}

fn answer<T: Metric, const N: usize>(
    view: &View<'_>,
    out: &mut Answers<'_>,
    rows: [MeasureId; N],
    measure: fn(&Project, RowRef, &Work) -> Result<T, Reason>,
) -> Result<(), Reason> {
    let earlier = bases(view)?;
    let head = view.head();
    let mut due: Vec<_> = rows
        .into_iter()
        .enumerate()
        .filter(|&(_, id)| out.is_due(id))
        .map(|(i, id)| (i, id, Rank::default()))
        .collect();

    let complete = |p: &Project| {
        p.settings().gaps.is_empty()
            && p.unkept().is_empty()
            && p.records().iter().all(|r| r.gaps.is_empty())
    };
    let weighed = view.all_files_available() && complete(head) && earlier.iter().all(complete);
    for (_, id, _) in &due {
        check_files(view, *id, out)?;
        if weighed {
            out.weighed(*id);
        }
    }

    flow_site::visit(view, |site| {
        let now = match measure(head, site.at, view.work()) {
            Ok(now) => now,
            Err(why) => {
                for (_, id, rank) in &mut due {
                    rank.include(&site, None);
                    if site.same_file {
                        out.unknown_before(*id, site.place().gap(why));
                    } else {
                        out.unknown(*id, site.place().gap(why));
                    }
                }
                return;
            }
        };
        let (same_tokens, before) = site.before(view.work(), |p, id, work| {
            measure(p, id, work).map(|c| rows.map(|row| c.value(row)))
        });
        for (i, id, rank) in &mut due {
            let value = now.value(*id);
            rank.include(&site, value.amount.as_number());
            let bases = &before[*i];
            if same_tokens && is_unchanged(bases, value) {
                rank.others += 1;
                continue;
            }
            let location = site.place();
            if let Some(detail) = now.detail(*id) {
                out.explain(*id, &location, detail);
            }
            out.value(
                *id,
                location,
                Sides {
                    head: value,
                    bases: bases.clone(),
                },
                Rests::OnPlace,
            );
        }
    })?;
    for (_, id, rank) in due {
        rank.finish(id, out);
    }
    Ok(())
}
