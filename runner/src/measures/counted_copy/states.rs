//! Each event requests a destination. Silence cannot prove a refusal.
use super::{
    Answers, Finding, Group, LineRange, Observed, Place, Reason, STATES, Sides, Value, View,
};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Arc;

fn match_sources(view: &View<'_>, seen: &Observed<'_>) -> Result<(), Reason> {
    use crate::engine::facts::{FunctionFlags, PathClass};
    let mut names = BTreeMap::new();
    for &(path, line, name) in seen.keys() {
        if names.insert(name, (path, line, false)).is_some() {
            return Err(Reason::UnclearLink);
        }
    }
    let head = view.head();
    for record in head.records() {
        let file = view.sources().file(record.file).ok_or(Reason::PartUnread)?;
        if file.class != PathClass::Product {
            continue;
        }
        view.work().draw(1 + record.functions.len() as u64)?;
        for function in &record.functions {
            let Some((path, line, matched)) = names.get_mut(head.name(function.name)) else {
                continue;
            };
            if *matched
                || file.path.as_ref() != Path::new(*path)
                || function.lines.first != *line
                || function.flags.has(FunctionFlags::TEST)
                || function.flags.has(FunctionFlags::NO_BODY)
            {
                return Err(Reason::UnclearLink);
            }
            *matched = true;
        }
    }
    if names.values().any(|(_, _, matched)| !matched) {
        return Err(Reason::UnclearLink);
    }
    Ok(())
}

pub(super) fn report(
    view: &View<'_>,
    out: &mut Answers<'_>,
    seen: Observed<'_>,
) -> Result<(), Reason> {
    let tables = &view.declared()?.states;
    if tables.is_empty() {
        return Err(Reason::NothingDeclared);
    }
    view.work()
        .draw(1 + tables.len() as u64 + seen.len() as u64)?;
    match_sources(view, &seen)?;
    let mut by_name = BTreeMap::new();
    for ((path, line, name), group) in seen {
        let place = Place::lines(&Arc::from(Path::new(path)), LineRange::one(line)).named(name);
        by_name.insert(name, (place, group));
    }
    let mut used = BTreeSet::new();
    for table in tables {
        if !used.insert(&table.name) {
            return Err(Reason::UnclearLink);
        }
        let Some((place, group)) = by_name.remove(table.name.as_str()) else {
            return Err(Reason::NotReported);
        };
        view.work()
            .draw(1 + table.allowed.len() as u64 + group.values.len() as u64)?;
        if let Some((count, note)) = group.transitions(&table.allowed)? {
            let mut finding = Finding::new(place, note);
            finding.sides = Sides::head(Value::count(count));
            out.finding(STATES, finding);
        }
    }
    if !by_name.is_empty() {
        return Err(Reason::NothingDeclared);
    }
    Ok(())
}

impl Group<'_> {
    fn transitions(&self, allowed: &[(String, String)]) -> Result<Option<(u64, String)>, Reason> {
        if !(1..=16).contains(&allowed.len()) {
            return Err(Reason::UnknownForm);
        }
        let mut names = BTreeSet::new();
        let mut edges = BTreeSet::new();
        for (a, b) in allowed {
            names.extend([a, b]);
            if !edges.insert((a, b)) {
                return Err(Reason::UnclearLink);
            }
        }
        if !(2..=4).contains(&names.len())
            || names
                .iter()
                .any(|s| s.is_empty() || s.len() > 48 || s.contains('>'))
        {
            return Err(Reason::UnknownForm);
        }
        if self
            .values
            .keys()
            .any(|key| key.split('>').any(|s| !names.iter().any(|&name| name == s)))
        {
            return Err(Reason::UnclearLink);
        }
        let mut missing = vec![];
        let mut accepted = vec![];
        let mut untried = vec![];
        let mut adjacent = 0;
        let mut possible = 0;
        for &a in &names {
            for &b in &names {
                let key = format!("{a}>{b}");
                match (edges.contains(&(a, b)), self.count(&key)?) {
                    (true, 0 | 2) => missing.push(key),
                    (false, 0) => untried.push(key),
                    (false, 1) => accepted.push(key),
                    (true, 1) | (false, 2) => {}
                    _ => return Err(Reason::UnknownForm),
                }
            }
        }
        for &(a, b) in &edges {
            for &(start, c) in &edges {
                if start == b {
                    possible += 1;
                    adjacent +=
                        usize::from(self.values.contains_key(format!("{a}>{b}>{c}").as_str()));
                }
            }
        }
        let count = (missing.len() + accepted.len() + untried.len()) as u64;
        if count == 0 {
            return Ok(None);
        }
        let mut notes = Vec::new();
        for (label, pairs) in [
            ("Allowed but never taken", missing),
            ("Forbidden but accepted", accepted),
            ("Forbidden and untried", untried),
        ] {
            if !pairs.is_empty() {
                notes.push(format!("{label}: {}.", pairs.join(", ")));
            }
        }
        notes.push(format!(
            "Consecutive allowed transitions covered {adjacent} of {possible} pairs."
        ));
        Ok(Some((count, notes.join(" "))))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapters::EvidenceFact;

    #[test]
    fn another_state_in_the_recording_cannot_pass_a_smaller_declaration() {
        let fact: EvidenceFact =
            serde_json::from_str(r#"{"row":"state-transition-coverage","item":"case","value":1}"#)
                .unwrap();
        let mut group = Group {
            item: "case",
            values: BTreeMap::new(),
        };
        let allowed = [
            ("a".into(), "a".into()),
            ("a".into(), "b".into()),
            ("b".into(), "a".into()),
            ("b".into(), "b".into()),
        ];
        for key in ["a>a", "a>b", "b>a", "b>b"] {
            group.values.insert(key, &fact);
        }
        assert_eq!(group.transitions(&allowed), Ok(None));
        for key in ["a>c", "b>c", "c>a", "c>b", "c>c"] {
            group.values.insert(key, &fact);
        }
        assert_eq!(group.transitions(&allowed), Err(Reason::UnclearLink));
    }
}
