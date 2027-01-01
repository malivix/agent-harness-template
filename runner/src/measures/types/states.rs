//! Ask only about a new record with an observed, finite set of constructions.
mod domain;
mod sites;
use super::{NAME, members};
use crate::engine::answer::{Amount, BaseMatch, Finding, Gap, Place, Reason, Sides, Value};
use crate::engine::facts::{NameId, RowRef, TypeForm};
use crate::engine::{Project, Work, Written};
use crate::measures::{Answers, MeasureId, View, shape::types::Scopes};
use domain::{Layout, Resolver, Symbol};
pub(super) use sites::notes;
use std::collections::{BTreeMap, HashMap, HashSet};

pub(super) const ROW: MeasureId = MeasureId("impossible-states");

struct Record {
    place: Place,
    name: NameId,
    layout: Option<Layout>,
    seen: HashSet<Vec<Symbol>>,
}

fn existing<'a>(
    bases: &'a [Project],
    scopes: &Scopes<'a>,
    work: &Work,
) -> Result<HashSet<members::Key>, Reason> {
    let mut keys = HashSet::new();
    for p in bases {
        for f in p.records() {
            let Some((scope, _)) = members::source(p, scopes, f)? else {
                continue;
            };
            work.draw(1 + f.types.len() as u64)?;
            keys.extend(
                f.types
                    .iter()
                    .filter_map(|ty| members::key(f, scope, ty.item)),
            );
        }
    }
    Ok(keys)
}

fn records<'a>(
    reader: &mut Resolver<'a>,
    scopes: &Scopes<'a>,
    old: &HashSet<members::Key>,
    out: &mut Answers<'_>,
) -> Result<BTreeMap<RowRef, Record>, Reason> {
    let mut answer = BTreeMap::new();
    let mut records = Vec::new();
    let mut keys = HashSet::new();
    let p = reader.project;
    for file in p.records() {
        let Some((scope, source)) = members::source(p, scopes, file)? else {
            continue;
        };
        reader
            .work
            .draw(1 + file.types.len() as u64 + file.members.len() as u64)?;
        for ty in &file.types {
            let Some(key) = members::key(file, scope, ty.item) else {
                continue;
            };
            let at = RowRef {
                file: file.file,
                row: ty.item,
            };
            if ty.form == TypeForm::Choice {
                reader.choices.insert(
                    at,
                    ty.members
                        .of(&file.members)
                        .iter()
                        .map(|m| m.name)
                        .collect(),
                );
            } else if ty.form == TypeForm::Record && !ty.members.of(&file.members).is_empty() {
                out.looked(ROW, 1);
                if old.contains(&key) {
                    continue;
                }
                if !keys.insert(key) {
                    return Err(Reason::UnclearLink);
                }
                let item = &file.items[ty.item as usize];
                let place = Place::lines(&source.path, item.lines).named(p.name(item.name));
                records.push((at, place, item.name, file, ty));
            }
        }
    }
    for (at, place, name, file, ty) in records {
        let layout = reader.layout(file, ty)?;
        answer.insert(
            at,
            Record {
                place,
                name,
                layout,
                seen: HashSet::new(),
            },
        );
    }
    Ok(answer)
}

fn collect(reader: &Resolver<'_>, records: &mut BTreeMap<RowRef, Record>) -> Result<(), Reason> {
    let mut uncertain = HashSet::new();
    for file in reader.project.records() {
        for site in file.notes_of(NAME).iter().filter(|n| n.kind == sites::SITE) {
            let Some(text) = site.name.map(|n| reader.project.name(n)) else {
                continue;
            };
            reader.work.draw(1 + text.len() as u64)?;
            let (path, values) = text.split_once(' ').unwrap_or((text, ""));
            let Some(at) = reader.target(file, path)? else {
                uncertain.extend(path.rsplit('.').next().and_then(|s| reader.project.find(s)));
                continue;
            };
            let Some(record) = records.get_mut(&at) else {
                continue;
            };
            let Some(layout) = &record.layout else {
                continue;
            };
            if let Some(tuple) = layout.tuple(reader, file, values)? {
                record.seen.insert(tuple);
            } else {
                record.layout = None;
            }
        }
    }
    for record in records.values_mut() {
        if uncertain.contains(&record.name) {
            record.layout = None;
        }
    }
    Ok(())
}

fn show(record: Record, bases: usize, out: &mut Answers<'_>) -> Result<(), Reason> {
    let n = u32::try_from(record.seen.len()).map_err(|_overflow| Reason::TooLarge)?;
    let Some(layout) = record.layout.filter(|_| n > 0) else {
        out.unknown(ROW, record.place.gap(Reason::UnknownForm));
        return Ok(());
    };
    // Compare the integers at the boundary, even for non-binary domains.
    if layout.product >= 4 * u128::from(n) {
        let bits = layout.bits - f64::from(n).log2();
        let text = format!(
            "I found {n} distinct combinations in this project, leaving {bits:.2} bits unused. Should the type allow the other combinations?"
        );
        let mut finding = Finding::new(record.place, text);
        finding.at_base = vec![BaseMatch::NotThere; bases];
        finding.sides = Sides::head(Value::exact(Amount::Number(bits)));
        out.finding(ROW, finding);
    }
    Ok(())
}

fn run(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let bases = view.bases()?;
    if bases.is_empty() {
        return Err(Reason::NoMergeBase);
    }
    let scopes = Scopes::new(view, bases.len());
    let old = existing(bases, &scopes, view.work())?;
    let mut reader = Resolver {
        project: view.head(),
        work: view.work(),
        written: Written::new(view.head(), view.work())?,
        choices: HashMap::new(),
    };
    out.looked(ROW, 0);
    let mut types = records(&mut reader, &scopes, &old, out)?;
    if !types.is_empty() {
        collect(&reader, &mut types)?;
    }
    for record in types.into_values() {
        show(record, bases.len(), out)?;
    }
    if super::access::ready(view, bases) {
        out.weighed(ROW);
    }
    Ok(())
}
pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Gap> {
    view.remaining(|part| run(part, out)).map_err(Gap::whole)
}
