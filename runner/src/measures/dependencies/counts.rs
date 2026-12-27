//! The row `dependency-graph-counts`: how many packages a lock file holds, how many of them in
//! several versions, and the longest chain of packages that need each other.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use crate::engine::answer::{BaseValue, Gap, Place, Reason, Rests, Sides, Value};
use crate::engine::{Graph, Work};
use crate::formats::LockFile;
use crate::measures::{Answers, MeasureId, View};

pub(super) const ROW: MeasureId = MeasureId("dependency-graph-counts");

/// The numbers of one lock, by name. One that the lock does not say is left out.
type Counts = Vec<(&'static str, u64)>;

fn counts(lock: &LockFile, work: &Work) -> Result<Counts, Reason> {
    work.draw(1 + lock.packages.len() as u64)?;
    let mut versions: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    let outside = lock.packages.iter().filter(|own| own.source.is_some());
    for own in outside {
        versions.entry(&own.name).or_default().insert(&own.version);
    }
    let all: usize = versions.values().map(BTreeSet::len).sum();
    let several = versions.values().filter(|own| own.len() > 1).count();
    let mut counts = vec![
        ("packages", all as u64),
        ("packages in several versions", several as u64),
    ];
    let mut edges = Vec::new();
    for (from, own) in (0..).zip(&lock.packages) {
        let Some(needs) = &own.needs else {
            // A list of requirements has no links.
            return Ok(counts);
        };
        edges.extend(needs.iter().map(|&to| (from, to)));
    }
    let count = u32::try_from(lock.packages.len()).map_err(|_error| Reason::TooLarge)?;
    let layers = Graph::from_edges(count, &edges)?.layers(work)?;
    let longest = layers.iter().max().map_or(0, |layer| u64::from(*layer) + 1);
    counts.push(("longest chain", longest));
    Ok(counts)
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Gap> {
    let formats = view.formats().map_err(Gap::whole)?;
    // `go.sum` keeps the hashes of old versions too, so nobody can count there what is in use.
    let locks = || {
        let all = formats.locks.iter();
        all.filter(|lock| !lock.path.ends_with("go.sum"))
    };
    out.looked(ROW, locks().count() as u64);
    let files = view.sources().change.files.iter();
    let changed: BTreeSet<_> = files.map(|file| &file.path).collect();
    let mut others = Vec::new();
    for lock in locks() {
        let head = counts(lock, view.work()).map_err(Gap::whole)?;
        if !changed.contains(&lock.path) {
            others.extend(
                head.iter()
                    .filter_map(|(_, count)| Value::count(*count).amount.as_number()),
            );
            continue;
        }
        let bases = view.base_formats().unwrap_or_default().iter();
        let bases = bases.map(|base| {
            let twin = base.locks.iter().find(|own| own.path == lock.path);
            twin.map(|twin| counts(twin, view.work())).transpose()
        });
        let bases: Vec<Option<Counts>> = bases.collect::<Result<_, _>>().map_err(Gap::whole)?;
        for (name, count) in head {
            let before = bases.iter().map(|base| {
                let mut own = base.iter().flatten();
                let own = own.find(|(other, _)| *other == name);
                match (base, own) {
                    (None, _) => BaseValue::Absent,
                    (Some(_), Some((_, before))) => BaseValue::same(Value::count(*before)),
                    (Some(_), None) => BaseValue::Unknown(Reason::PartUnread),
                }
            });
            let sides = Sides {
                head: Value::count(count),
                bases: before.collect(),
            };
            let place = Place {
                path: Some(Arc::clone(&lock.path)),
                ..Place::project()
            };
            out.value(ROW, place.named(name), sides, Rests::OnPlace);
        }
    }
    for gap in &formats.gaps {
        let kind = crate::formats::FormatKind::of(&gap.path);
        // A lock that is as it was brought no number, unless it is the only one.
        let is_due = changed.contains(&gap.path) || locks().next().is_none();
        if kind == Some(crate::formats::FormatKind::Lock) && is_due {
            out.unknown(ROW, gap.clone());
        }
    }
    out.population(ROW, others);
    Ok(())
}
