//! An added member can also affect a function outside the changed files.
use super::super::members::Key;
use super::MISSED;
use super::side::{Fields, Side, Usage};
use crate::engine::answer::{BaseMatch, Finding, Reason};
use crate::engine::facts::NameId;
use crate::engine::{Project, Work};
use crate::measures::{Answers, View, settings};
use std::collections::{BTreeMap, BTreeSet};

struct Added<'a> {
    old: Vec<&'a Fields>,
    new: Vec<NameId>,
}
type Index<'a> = BTreeMap<Key, Added<'a>>;

fn changes<'a>(head: &Side, bases: &'a [Side], work: &Work) -> Result<Index<'a>, Reason> {
    let mut changes = Index::new();
    for (&key, now) in &head.fields {
        let old: Option<Vec<_>> = bases.iter().map(|b| b.fields.get(&key)).collect();
        let Some(old) = old else { continue };
        if old
            .iter()
            .any(|f| f.names.len() < 3 || f.choice != now.choice)
        {
            continue;
        }
        work.draw(1 + now.names.len() as u64 * bases.len() as u64)?;
        let new: Vec<_> = now
            .names
            .iter()
            .copied()
            .filter(|n| old.iter().all(|f| !f.names.contains(n)))
            .collect();
        if new.is_empty() {
            continue;
        }
        if now.duplicate || old.iter().any(|f| f.duplicate) {
            return Err(Reason::UnclearLink);
        }
        changes.insert(key, Added { old, new });
    }
    Ok(changes)
}

struct Review<'a> {
    project: &'a Project,
    work: &'a Work,
    allowed: BTreeSet<&'a str>,
}

impl Review<'_> {
    fn ask(
        &self,
        out: &mut Answers<'_>,
        u: &Usage,
        (key, used): (Key, &BTreeSet<NameId>),
        added: &Added<'_>,
    ) -> Result<(), Reason> {
        let mut least = (1, 1);
        for old in &added.old {
            self.work.draw(1 + used.len() as u64)?;
            let count = used.iter().filter(|n| old.names.contains(n)).count();
            let size = old.names.len();
            if count * 5 < size * 4 {
                return Ok(());
            }
            if count * least.1 <= size * least.0 {
                least = (count, size);
            }
        }
        let function = u.place.name.as_deref().unwrap_or_default();
        let path = u.place.path.as_deref().ok_or(Reason::PartUnread)?.display();
        let ty = self.project.name(key.2);
        self.work.draw(added.new.len() as u64)?;
        for name in added.new.iter().filter(|n| !used.contains(n)) {
            let field = self.project.name(*name);
            let id = format!("{path}:{function}:{ty}.{field}");
            if self.allowed.contains(id.as_str()) {
                continue;
            }
            let place = u.place.clone().named(&format!("{function} {ty}.{field}"));
            let text = format!(
                "This function uses {} of {} earlier members of {ty}. Should it also handle {field}?",
                least.0, least.1
            );
            let mut finding = Finding::new(place, text);
            finding.at_base = vec![BaseMatch::NotThere; added.old.len()];
            out.finding(MISSED, finding);
        }
        Ok(())
    }
}

pub(super) fn show(
    view: &View<'_>,
    out: &mut Answers<'_>,
    head: &Side,
    bases: &[Side],
) -> Result<(), Reason> {
    let changes = changes(head, bases, view.work())?;
    out.looked(MISSED, head.fields.len() as u64);
    if changes.is_empty() {
        return Ok(());
    }
    let day = crate::clock::utc_time(crate::clock::now());
    let review = Review {
        project: view.head(),
        work: view.work(),
        allowed: settings::approved(MISSED, view.base_declared()?, &day[..10]),
    };
    let mut relevant = BTreeSet::new();
    for key in changes.keys() {
        relevant.extend(head.fields[key].names.iter().copied());
    }
    for u in head.functions.values() {
        if u.unclear.iter().any(|(_, field)| relevant.contains(field)) {
            out.unknown(MISSED, u.place.gap(Reason::UnclearLink));
            continue;
        }
        for (&key, used) in &u.used {
            if let Some(added) = changes.get(&key) {
                review.ask(out, u, (key, used), added)?;
            }
        }
    }
    Ok(())
}
