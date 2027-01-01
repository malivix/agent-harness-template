//! An index of four independent answers. Never issue a second warning.
use super::{Answers, Catalog, Crossing, Judged, MeasureId, Row, Unit, View, size};
use crate::engine::answer::{
    Bound, Finding, Gap, Newness, Origin, Outcome, Place, Reason, Sides, Value,
};
use std::sync::LazyLock;

pub(crate) const ROW: MeasureId = MeasureId("architecture-smells");
const SIZE: MeasureId = MeasureId("lines-of-code");
pub(crate) const SOURCES: [(MeasureId, &str); 4] = [
    (MeasureId("new-dependency-cycle"), "New cycles"),
    (MeasureId("fan-in-fan-out"), "New hubs"),
    (
        MeasureId("instability-distance"),
        "Less stable dependencies",
    ),
    (SIZE, "Files with size changes"),
];

pub(super) fn includes(id: MeasureId) -> bool {
    SOURCES.iter().any(|&(own, _)| own == id)
}

/// A new dependency on a less stable package is selected by the unit itself.
pub(crate) fn marked(crossing: Crossing) -> bool {
    matches!(crossing, Crossing::Beyond | Crossing::ByUnit)
}

/// One made project normally asks one unit. Include the sources without
/// re-reading the project or recursively asking for the same overview.
pub(crate) fn add_sources(rows: &mut Vec<&Row>, units: &mut Vec<&dyn Unit>) -> Result<(), Reason> {
    static CATALOG: LazyLock<Result<Catalog, Reason>> =
        LazyLock::new(|| Catalog::load().map_err(|_error| Reason::NotBuilt));
    let catalog = CATALOG.as_ref().map_err(|why| *why)?;
    for (id, _) in SOURCES {
        rows.push(catalog.find(id.0).ok_or(Reason::NotBuilt)?);
    }
    units.push(&size::UNIT);
    Ok(())
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Gap> {
    if view.bases().map_err(Gap::whole)?.is_empty() {
        return Err(Gap::whole(Reason::NoMergeBase));
    }
    out.looked(ROW, SOURCES.len() as u64);
    Ok(())
}

type Reading = Result<(u64, Origin), Reason>;

#[derive(Default)]
pub(super) struct Tally {
    over: u64,
    unclear: bool,
}

/// Count the original decisions as they are made. A normal run collects
/// the same iterator directly, without a second pass over the findings.
pub(super) fn collect(
    marks: impl Iterator<Item = Crossing>,
    tally: Option<&mut Tally>,
) -> Vec<Crossing> {
    let Some(tally) = tally else {
        return marks.collect();
    };
    marks
        .inspect(|mark| {
            tally.over += u64::from(marked(*mark));
            tally.unclear |= *mark == Crossing::NotComparable;
        })
        .collect()
}

#[derive(Default)]
pub(super) struct Overview {
    index: Option<usize>,
    parts: [Option<Reading>; 4],
    incomplete: bool,
}

impl Overview {
    pub(super) fn keep(&mut self, index: usize, result: &Judged, tally: &Tally) {
        if result.row == ROW {
            self.index = Some(index);
            return;
        }
        let Some(slot) = SOURCES.iter().position(|&(id, _)| id == result.row) else {
            return;
        };
        let part = match &result.outcome {
            Outcome::Found {
                rows, open, origin, ..
            } => {
                let observed = if result.row == SIZE {
                    rows.len() as u64
                } else {
                    tally.over
                };
                // A package can lack a ratio, yet have a definite new link.
                self.incomplete |= !open.is_empty();
                open.iter()
                    .find(|g| g.reason != Reason::Undefined)
                    .map_or_else(
                        || {
                            if tally.unclear {
                                Err(Reason::LimitNotProven)
                            } else {
                                Ok((observed, *origin))
                            }
                        },
                        |gap| Err(gap.reason),
                    )
            }
            Outcome::Clear { origin, .. } | Outcome::Unchanged { origin, .. } => Ok((0, *origin)),
            Outcome::NotHere => Ok((0, Origin::Fresh)),
            Outcome::NoneNew { open, .. } => {
                Err(open.first().map_or(Reason::UnclearLink, |g| g.reason))
            }
            Outcome::Unknown { why, origin, .. } if why.as_slice() == [Reason::Undefined] => {
                self.incomplete = true;
                Ok((0, *origin))
            }
            Outcome::Unknown { why, .. } => {
                Err(why.first().copied().unwrap_or(Reason::NotReported))
            }
        };
        self.parts[slot] = Some(part);
    }

    pub(super) fn finish(self, results: &mut [Judged]) {
        let Some(index) = self.index else {
            return;
        };
        let own = &mut results[index];
        let Outcome::Clear { mut origin, .. } = own.outcome else {
            return;
        };
        let mut rows = Vec::new();
        let mut why = Vec::new();
        for ((id, label), part) in SOURCES.into_iter().zip(self.parts) {
            let (n, from) = match part.unwrap_or(Err(Reason::NotReported)) {
                Ok(pair) => pair,
                Err(reason) => {
                    why.push(reason);
                    continue;
                }
            };
            if let Origin::Stored { oldest } = from {
                let oldest = match origin {
                    Origin::Fresh => oldest,
                    Origin::Stored { oldest: prior } => oldest.min(prior),
                };
                origin = Origin::Stored { oldest };
            }
            if n == 0 {
                continue;
            }
            let mut item = Finding::new(Place::project().named(label), format!("{label} in {id}."));
            item.also_reported_by = Some(id.0);
            item.sides = Sides::head(Value::count(n));
            rows.push((item, Newness::NotAsked));
        }
        if self.incomplete {
            why.push(Reason::Undefined);
        }
        if !why.is_empty() && (rows.is_empty() || why != [Reason::Undefined]) {
            why.sort_unstable();
            why.dedup();
            let open = why.iter().copied().map(Gap::whole).collect();
            own.outcome = Outcome::Unknown { why, open, origin };
        } else if rows.is_empty() {
            own.outcome = Outcome::Clear {
                examined: SOURCES.len() as u64,
                origin,
            };
        } else {
            own.crossings = vec![Crossing::NoMark; rows.len()];
            own.outcome = Outcome::Found {
                rows,
                bound: if self.incomplete {
                    Bound::AtLeast
                } else {
                    Bound::Exact
                },
                origin,
                open: why.into_iter().map(Gap::whole).collect(),
            };
        }
    }
}
