//! Compare the actual service graph on each side with complete local trials.
use super::{Answers, MeasureId, NAME, Reason, View, tool_reports};
use crate::adapters::{Attempt, Blocked, DependencyRun, DependencyTrace, Fault};
use crate::config::declared::{Declared, ServiceCall, ServiceRole, service_label};
use crate::engine::{
    Work,
    answer::{BaseMatch, Finding, Place},
    facts::SideSet,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};
mod alerts;
mod optional;

const COVER: MeasureId = MeasureId("dependency-fault-coverage");
const OPTIONAL: MeasureId = MeasureId("optional-became-critical");
const ALERT: MeasureId = MeasureId("fault-visibility");
pub(super) const ROWS: &[MeasureId] = &[COVER, OPTIONAL, ALERT];

type Edge<'a> = (&'a str, &'a str);
type Disable<'a> = (&'a str, &'a str, &'a str);

#[derive(Default)]
struct Model<'a> {
    critical: BTreeSet<&'a str>,
    calls: BTreeMap<Edge<'a>, &'a ServiceCall>,
    tries: BTreeMap<(Edge<'a>, Fault), Vec<&'a Attempt>>,
    blocked: BTreeMap<Disable<'a>, &'a Blocked>,
}

impl<'a> Model<'a> {
    fn build(d: &'a Declared, run: &'a DependencyRun, work: &Work) -> Result<Self, Reason> {
        let mut model = Self::default();
        let mut names = BTreeSet::new();
        for service in &d.services {
            work.draw(1 + service.calls.len() as u64)?;
            let name = service.name.as_str();
            if !service_label(name) || !names.insert(name) {
                return Err(Reason::UnclearLink);
            }
            if service.role == ServiceRole::Critical {
                model.critical.insert(name);
            }
            for call in &service.calls {
                if !service_label(&call.to) || model.calls.insert((name, &call.to), call).is_some()
                {
                    return Err(Reason::UnclearLink);
                }
            }
        }
        if model.calls.keys().any(|(_, to)| !names.contains(to)) {
            return Err(Reason::UnclearLink);
        }
        for a in &run.attempts {
            let edge = (a.from.as_str(), a.to.as_str());
            if !model.calls.contains_key(&edge) {
                return Err(Reason::UnclearLink);
            }
            model.tries.entry((edge, a.fault)).or_default().push(a);
        }
        for b in &run.blocked {
            if !model.calls.contains_key(&(b.from.as_str(), b.to.as_str()))
                || !names.contains(b.entry.as_str())
            {
                return Err(Reason::UnclearLink);
            }
            model.blocked.insert((&b.entry, &b.from, &b.to), b);
        }
        Ok(model)
    }

    fn covered(&self, edge: Edge<'_>, fault: Fault) -> bool {
        self.tries
            .get(&(edge, fault))
            .is_some_and(|attempts| attempts.iter().any(|a| a.covered()))
    }

    fn coverage(&self, out: &mut Answers<'_>, history: &[Self]) -> Result<(), Reason> {
        if self.calls.is_empty() && history.iter().all(|old| old.calls.is_empty()) {
            return Err(Reason::NothingDeclared);
        }
        for (&edge, call) in &self.calls {
            let (from, to) = edge;
            let name = format!("{from} to {to}");
            let mut covered = 0;
            for fault in Fault::ALL {
                if self.covered(edge, fault) {
                    covered += 1;
                    continue;
                }
                let mut hit = Finding::new(
                    Place::default().named(&format!("{name} {}", fault.label())),
                    "No test reached this injected failure and passed an assertion about the result.",
                );
                hit.at_base = history
                    .iter()
                    .map(|old| {
                        BaseMatch::from(
                            old.calls.get(&edge) == Some(call) && !old.covered(edge, fault),
                        )
                    })
                    .collect();
                out.finding(COVER, hit);
            }
            out.completed_test(
                COVER,
                &name,
                BTreeMap::from([("covered", covered), ("total", Fault::ALL.len())]),
            );
        }
        Ok(())
    }
}

fn current(view: &View<'_>) -> Result<Declared, Reason> {
    view.declared()?;
    view.work().draw(view.sources().files.len() as u64)?;
    let files = view.indexed_files(SideSet::HEAD);
    let (_, source) = files
        .get(Path::new("harness/declared.toml"))
        .ok_or(Reason::NothingDeclared)?;
    if source.hidden {
        return Err(Reason::HiddenByGit);
    }
    toml::from_str(&view.read_text(source)?).map_err(|_syntax| Reason::UnknownForm)
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>, row: MeasureId) -> Result<(), Reason> {
    let Some(report) = tool_reports::for_grouping(view, out, row, NAME.0)? else {
        return Ok(());
    };
    let declared = current(view)?;
    let bases = view.base_declared()?;
    for fact in report.facts_of(row.0) {
        let data: DependencyTrace = super::decode(view, fact)?;
        if data.bases.len() != bases.len() {
            return Err(Reason::NoBaseReport);
        }
        let now = Model::build(&declared, &data.head, view.work())?;
        if row == ALERT
            && declared.call_alerts.iter().any(|rule| {
                !now.calls
                    .contains_key(&(rule.caller.as_str(), rule.to.as_str()))
            })
        {
            return Err(Reason::UnclearLink);
        }
        let history = bases
            .iter()
            .zip(&data.bases)
            .map(|(d, run)| Model::build(d, run, view.work()))
            .collect::<Result<Vec<_>, _>>()?;
        match row {
            COVER => now.coverage(out, &history)?,
            OPTIONAL => optional::check(view, out, &now, &history)?,
            ALERT => alerts::check(view, out, &now, &history)?,
            _ => return Err(Reason::UnknownForm),
        }
    }
    Ok(())
}
