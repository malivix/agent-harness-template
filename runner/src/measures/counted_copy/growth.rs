//! Pair measured slopes only after checking both source locations and the base suite.
use super::{
    Amount, Answers, GROWTH, LineRange, Observed, Place, Reason, Rests, Sides, Value, View,
};
use crate::engine::answer::BaseValue;
use crate::engine::facts::{FunctionFlags, PathClass, SideSet};
use std::collections::BTreeMap;
use std::path::Path;

type Locations<'a> = BTreeMap<(&'a str, &'a str), Option<LineRange>>;

fn locations<'a>(
    view: &'a View<'_>,
    project: &'a crate::engine::Project,
) -> Result<Locations<'a>, Reason> {
    let mut keys = BTreeMap::new();
    for record in project.records() {
        let file = view.sources().file(record.file).ok_or(Reason::PartUnread)?;
        if file.class != PathClass::Product {
            continue;
        }
        let path = file.path.to_str().ok_or(Reason::Unreadable)?;
        view.work().draw(1 + record.functions.len() as u64)?;
        for function in &record.functions {
            if function.flags.has(FunctionFlags::TEST) || function.flags.has(FunctionFlags::NO_BODY)
            {
                continue;
            }
            let name = project.name(function.name);
            keys.entry((path, name))
                .and_modify(|pair| *pair = None)
                .or_insert(Some(function.lines));
        }
    }
    Ok(keys)
}

pub(super) fn report(
    view: &View<'_>,
    out: &mut Answers<'_>,
    seen: Observed<'_>,
) -> Result<(), Reason> {
    let [base] = view.bases()? else {
        return Err(Reason::NoMergeBase);
    };
    let now = locations(view, view.head())?;
    let old = locations(view, base)?;
    let files = view.indexed_files(SideSet::base(0));
    for ((path, line, name), group) in seen {
        let fact = group.values.get("power").ok_or(Reason::UnknownForm)?;
        let link = fact.text.as_deref().ok_or(Reason::UnknownForm)?;
        let (before, hash, suite, suite_hash): (u32, String, String, String) =
            serde_json::from_str(link).map_err(|_error| Reason::UnknownForm)?;
        let key = (path, name);
        let Some(Some(span)) = now.get(&key) else {
            return Err(Reason::UnclearLink);
        };
        let Some(Some(old_span)) = old.get(&key) else {
            return Err(Reason::UnclearLink);
        };
        if group.values.len() != 1 || span.first != line || old_span.first != before {
            return Err(Reason::UnclearLink);
        }
        let (_, file) = files.get(Path::new(path)).ok_or(Reason::OtherTree)?;
        let (_, tests) = files.get(Path::new(&suite)).ok_or(Reason::OtherTree)?;
        if crate::sha256::hex(view.read_text(file)?.as_bytes()) != hash
            || crate::sha256::hex(view.read_text(tests)?.as_bytes()) != suite_hash
        {
            return Err(Reason::OtherTree);
        }
        let prior = fact.base.ok_or(Reason::NoBaseReport)?;
        let change = super::change_of(view.sources(), &file.path);
        if !change.is_some_and(|delta| {
            delta.touches(*span) || delta.removed.iter().any(|range| range.touches(*old_span))
        }) {
            out.population(GROWTH, [fact.value]);
            continue;
        }
        let sides = Sides {
            head: Value::exact(Amount::Number(fact.value)),
            bases: vec![BaseValue::same(Value::exact(Amount::Number(prior)))],
        };
        let place = Place::lines(&file.path, LineRange::one(line)).named(name);
        out.value(GROWTH, place, sides, Rests::OnPlace);
    }
    Ok(())
}
