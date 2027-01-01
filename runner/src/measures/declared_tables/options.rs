//! Coverage of all valid tuples and of pairs touching a changed option.
mod coverage;
mod domain;
mod matrix;
use crate::config::declared::Combinations;
use crate::engine::{
    Work,
    answer::{Amount, Place, Reason, Rests, Sides, Value},
};
use crate::measures::{Answers, Crossing, MeasureId, View};
use coverage::Count;
use domain::Space;
use std::collections::BTreeMap;

pub(super) const GENERAL: MeasureId = MeasureId("t-way-coverage");
pub(super) const PAIRS: MeasureId = MeasureId("option-pair-coverage");
type Suites<'a> = BTreeMap<&'a str, &'a Combinations>;
fn index<'a>(entries: &'a [Combinations], work: &Work) -> Result<Suites<'a>, Reason> {
    let mut suites = Suites::new();
    for spec in entries {
        work.draw(1 + spec.name.len() as u64)?;
        if suites.insert(&spec.name, spec).is_some() {
            return Err(Reason::UnknownForm);
        }
    }
    Ok(suites)
}

fn compare(
    view: &View<'_>,
    strength: usize,
    old: &[Option<&Combinations>],
    current: &Count,
) -> Result<Crossing, Reason> {
    if strength == 2 {
        return Ok(if current.covered < current.total {
            Crossing::Beyond
        } else {
            Crossing::Within
        });
    }
    if old.is_empty() {
        return Ok(Crossing::NoMark);
    }
    let formats = view.base_formats()?;
    let mut result = Crossing::Within;
    for (i, suite) in old.iter().enumerate() {
        let Some(suite) = suite.filter(|s| s.strength.map(usize::from) == Some(strength)) else {
            return Ok(Crossing::NoMark);
        };
        let before = Space::read(suite, view.work())?;
        matrix::verify(
            &before,
            formats.get(i).ok_or(Reason::PartUnread)?,
            view.work(),
        )?;
        let previous = coverage::count(&before, strength, &[], view.work())?.all;
        if previous.total == 0 {
            return Ok(Crossing::NoMark);
        }
        if current.below(&previous) {
            result = Crossing::Beyond;
        }
    }
    Ok(result)
}
fn report(
    out: &mut Answers<'_>,
    row: MeasureId,
    (name, strength): (&str, usize),
    count: &Count,
    limit: Crossing,
) {
    let label = match strength {
        1 => "single options",
        2 => "pairs",
        _ => "triples",
    };
    let place = Place::project().named(&format!("{name} {label}"));
    let part = count.covered;
    let whole = count.total;
    let mut text = format!("Completed configurations cover {part} of {whole} valid {label}.");
    if let Some(first) = &count.first {
        text.push_str(" No completed test covers ");
        text.push_str(first);
        text.push('.');
    }
    if limit == Crossing::NoMark {
        text.push_str(" No comparable earlier result.");
    }
    out.looked(row, whole);
    out.declared_result(row, &place, limit);
    out.explain(row, &place, text);
    let value = Value::exact(Amount::Share { part, whole });
    out.value(row, place, Sides::head(value), Rests::OnScope);
}

fn suite(
    view: &View<'_>,
    out: &mut Answers<'_>,
    spec: &Combinations,
    old: &[Option<&Combinations>],
) -> Result<(), Reason> {
    let space = Space::read(spec, view.work())?;
    matrix::verify(&space, view.formats()?, view.work())?;
    let strength = if out.is_due(GENERAL) {
        usize::from(spec.strength.unwrap_or(2))
    } else {
        0
    };
    let changed = if out.is_due(PAIRS) && !old.is_empty() {
        space.changed(old, view.work())?
    } else {
        vec![]
    };
    let counts = coverage::count(&space, strength, &changed, view.work())?;
    if counts.pairs.total > 0 {
        report(out, PAIRS, (&spec.name, 2), &counts.pairs, Crossing::Within);
    }
    if counts.all.total > 0 {
        let limit = compare(view, strength, old, &counts.all)?;
        report(out, GENERAL, (&spec.name, strength), &counts.all, limit);
    }
    Ok(())
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let current = index(&view.declared()?.combinations, view.work())?;
    if current.is_empty() {
        return Err(Reason::NothingDeclared);
    }
    let mut bases = Vec::new();
    let loaded = view.remaining(|part| {
        for base in part.base_declared()? {
            bases.push(index(&base.combinations, part.work())?);
        }
        Ok(())
    });
    if let Err(why) = loaded
        && why != Reason::NoMergeBase
    {
        return Err(why);
    }
    if bases.is_empty() {
        out.unknown(
            PAIRS,
            crate::engine::answer::Gap::whole(Reason::NoMergeBase),
        );
    }
    out.looked(GENERAL, 0);
    out.looked(PAIRS, 0);
    for (name, spec) in current {
        let old: Vec<_> = bases.iter().map(|b| b.get(name).copied()).collect();
        suite(view, out, spec, &old)?;
    }
    Ok(())
}
