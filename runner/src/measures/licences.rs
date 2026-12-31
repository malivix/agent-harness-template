//! Compare exact locked dependencies under one policy shared by all best bases.
use super::{Answers, MeasureId, Unit, UnitName, View};
use crate::engine::answer::{Finding, Gap, Place, Reason};
mod scope;
use crate::engine::facts::{ChangeStatus, SideSet};
use scope::Scope;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Arc;

const ROW: MeasureId = MeasureId("licence-conflicts");
const NAME: UnitName = UnitName("licences");
pub(super) const UNIT: Licences = Licences;

#[derive(Debug)]
pub(super) struct Licences;

/// Keep separate gaps for different package versions in the same file.
pub(crate) fn licence_gap(path: &Path, key: &str, why: Reason) -> Gap {
    let location = format!("{} ({key})", path.display());
    Gap::file(&Arc::from(Path::new(&location)), why)
}

impl Unit for Licences {
    fn name(&self) -> UnitName {
        NAME
    }
    fn run(&self, view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
        out.looked(ROW, 0);
        let head = Scope::read(view, out, SideSet::HEAD, view.formats()?)?.packages;
        if head.0.is_empty() {
            return Ok(());
        }
        let mut bases = Vec::new();
        for (i, formats) in view.base_formats()?.iter().enumerate() {
            bases.push(Scope::read(view, out, SideSet::base(i), formats)?);
        }
        let rules = policy(view, bases.len())?;
        let records = read(view, &rules)?;
        let mut moved = BTreeMap::new();
        for file in &view.change()?.files {
            view.work().draw(1)?;
            if file.status == ChangeStatus::Renamed {
                moved.insert(
                    &file.path,
                    file.old_path.as_ref().ok_or(Reason::UnclearLink)?,
                );
            }
        }
        for ((path, name), versions) in &head.0 {
            for key in versions {
                view.work().draw(1)?;
                let place = Place {
                    path: Some(Arc::clone(path)),
                    ..Place::project()
                }
                .named(key);
                let Some(record) = records.get(key.as_str()) else {
                    return Err(Reason::NotReported);
                };
                let expr = match record {
                    Err(why) => {
                        out.unresolved_item(ROW, licence_gap(path, key, *why));
                        continue;
                    }
                    Ok(None) => {
                        out.looked(ROW, 1);
                        continue;
                    }
                    Ok(Some(expr)) => expr,
                };
                out.looked(ROW, 1);
                let text = format!("declares {expr}, which the recorded policy rejects");
                let mut finding = Finding::new(place, text);
                let first = moved.get(path).copied().unwrap_or(path);
                let (primary, others) = bases.split_first().ok_or(Reason::NoMergeBase)?;
                finding.at_base.push(primary.previous(first, name, key));
                finding
                    .at_base
                    .extend(others.iter().map(|base| base.unpaired(path, name, key)));
                out.finding(ROW, finding);
            }
        }
        Ok(())
    }
}

fn policy(view: &View<'_>, count: usize) -> Result<String, Reason> {
    let bases = view.base_declared()?;
    if bases.is_empty() || count != bases.len() {
        return Err(Reason::NoMergeBase);
    }
    let mut policy = None;
    for base in bases {
        let mut terms = BTreeSet::new();
        for term in &base.licence_allow {
            view.work().draw(1 + term.len() as u64)?;
            if term.is_empty()
                || !term
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.'))
                || !terms.insert(term.as_str())
            {
                return Err(Reason::UnknownForm);
            }
        }
        if terms.is_empty() {
            return Err(Reason::NothingDeclared);
        }
        let digest =
            crate::sha256::hex(terms.into_iter().collect::<Vec<_>>().join("\n").as_bytes());
        if policy.as_ref().is_some_and(|old| old != &digest) {
            return Err(Reason::UnclearLink);
        }
        policy = Some(digest);
    }
    policy.ok_or(Reason::NothingDeclared)
}

type Records<'a> = BTreeMap<&'a str, Result<Option<&'a str>, Reason>>;

fn read<'a>(view: &View<'a>, policy: &str) -> Result<Records<'a>, Reason> {
    let report = view.evidence(NAME.0)?;
    let bad = Reason::UnknownForm;
    let done = report.done.get(ROW.0).map_or(&[][..], Vec::as_slice);
    let probe = report.request.is_empty() && report.tree.is_empty() && done.len() == 1;
    let mut pending: BTreeSet<_> = done.iter().map(String::as_str).collect();
    if pending.len() != done.len()
        || !report.complete
        || report.more_items.get(ROW.0).is_some_and(|v| !v.is_empty())
    {
        return Err(bad);
    }
    let mut expected: BTreeSet<_> = super::release_items(view.formats()?, &[])
        .into_iter()
        .collect();
    let mut result = Records::new();
    for left in report.left_out_of(ROW.0) {
        if left.item == crate::adapters::LeftOut::WHOLE_ROW {
            return Err(left.reason());
        }
        if !expected.remove(left.item.as_str()) {
            return Err(bad);
        }
        result.insert(&left.item, Err(left.reason()));
    }
    for fact in report.facts_of(ROW.0) {
        let key = fact.name.as_deref().ok_or(bad)?;
        let item = if probe {
            fact.item == done[0]
        } else {
            fact.item == key && pending.remove(key)
        };
        let expr = fact.text.as_deref().ok_or(bad)?;
        view.work().draw(1 + expr.len() as u64)?;
        if !item
            || !expected.remove(key)
            || fact.unit.as_deref() != Some(policy)
            || fact.base.is_some()
            || fact.path.is_some()
            || fact.line.is_some()
            || fact.tries.is_some()
            || expr.is_empty()
            || expr.len() > 4096
            || expr.contains(char::is_control)
        {
            return Err(bad);
        }
        let conflict = match fact.value {
            0.0 => None,
            1.0 => Some(expr),
            _ => return Err(bad),
        };
        result.insert(key, Ok(conflict));
    }
    if (!probe && !pending.is_empty()) || !expected.is_empty() {
        return Err(Reason::NotReported);
    }
    Ok(result)
}
#[cfg(test)]
mod tests;
