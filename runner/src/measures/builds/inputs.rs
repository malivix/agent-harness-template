//! Match each build or setup observation to a previously declared step.
use super::{
    Answers, Declared, EvidenceFact, MeasureId, Place, Reason, View, drift, gap, plans,
    whole_number,
};
use crate::adapters::Observation;
use crate::config::declared::BuildInput;
use crate::engine::answer::{BaseMatch, Finding};
use std::collections::BTreeMap;

pub(super) const ROW: MeasureId = MeasureId("undeclared-build-inputs");
pub(super) const SETUP: MeasureId = MeasureId("setup-idempotence");

fn declared(base: &Declared, row: MeasureId) -> impl Iterator<Item = (&str, &[String])> {
    let inputs = base
        .build_inputs
        .iter()
        .take(if row == ROW {
            base.build_inputs.len()
        } else {
            0
        })
        .map(|s| (s.step.as_str(), s.inputs.as_slice()));
    let jobs = base
        .setups
        .iter()
        .take(if row == SETUP { base.setups.len() } else { 0 })
        .map(|s| (s.step.as_str(), s.allow_restarts.as_slice()));
    let saved = base
        .plans
        .iter()
        .take(if row == plans::ROW {
            base.plans.len()
        } else {
            0
        })
        .map(|s| (s.step.as_str(), s.kinds.as_slice()));
    let checks = base
        .drift
        .iter()
        .take(if row == drift::ROW {
            base.drift.len()
        } else {
            0
        })
        .map(|s| (s.step.as_str(), s.ignore.as_slice()));
    inputs.chain(jobs).chain(saved).chain(checks)
}

type Steps<'a> = BTreeMap<&'a str, Result<std::borrow::Cow<'a, [String]>, Reason>>;

fn steps(bases: &[Declared], row: MeasureId) -> Result<Steps<'_>, Reason> {
    if bases.is_empty() {
        return Err(Reason::NoMergeBase);
    }
    let mut common = Steps::new();
    for (index, base) in bases.iter().enumerate() {
        let mut here = Steps::new();
        for (step, items) in declared(base, row) {
            let paths = (BuildInput::valid_step(step)
                && BuildInput::paths(items)
                && (row != SETUP || items.iter().all(|s| BuildInput::valid_step(s)))
                && (row != drift::ROW || drift::valid(items))
                && (row != plans::ROW || plans::valid(items)))
            .then_some(std::borrow::Cow::Borrowed(items))
            .ok_or(Reason::UnknownForm);
            here.entry(step)
                .and_modify(|v| *v = Err(Reason::UnknownForm))
                .or_insert(paths);
        }
        if index == 0 {
            common = here;
        } else {
            for key in here.keys() {
                common.entry(key).or_insert(Err(Reason::UnclearLink));
            }
            for (key, value) in &mut common {
                if here.get(key) == Some(value) {
                    continue;
                }
                // Use only agreed classifications and exceptions.
                if let (plans::ROW | drift::ROW, Ok(earlier), Some(Ok(list))) =
                    (row, &mut *value, here.get(key))
                {
                    earlier
                        .to_mut()
                        .retain(|kind| list.binary_search(kind).is_ok());
                } else {
                    *value = Err(Reason::UnclearLink);
                }
            }
        }
        if common.len() > 8192 {
            return Err(Reason::TooLarge);
        }
    }
    if common.is_empty() {
        return Err(Reason::NothingDeclared);
    }
    Ok(common)
}

pub(crate) fn input_items(bases: &[Declared], row: MeasureId) -> Vec<String> {
    steps(bases, row)
        .unwrap_or_default()
        .into_iter()
        .filter(|(_, r)| r.is_ok())
        .map(|(k, _)| k.to_owned())
        .collect()
}

fn parse(row: MeasureId, fact: &EvidenceFact, bases: usize) -> Result<Vec<Observation>, Reason> {
    let bad = Reason::UnknownForm;
    let unit = match row {
        SETUP => "setup",
        plans::ROW => "plans",
        drift::ROW => "drift",
        _ => "inputs",
    };
    super::check_unit(fact, unit)?;
    if fact.base.is_some() || whole_number(fact.value) != Some(1) {
        return Err(bad);
    }
    let data: Vec<Observation> =
        serde_json::from_str(fact.text.as_deref().ok_or(bad)?).map_err(|_error| bad)?;
    if data.len() != bases + 1 {
        return Err(Reason::NoBaseReport);
    }

    if data
        .iter()
        .any(|o| !o.valid(unit) || !o.compatible(&data[0]))
    {
        return Err(bad);
    }
    Ok(data)
}

#[derive(Clone, Copy)]
enum Issue {
    Undeclared,
    Unused,
}

fn previous(step: &str, path: &String, issue: Issue, obs: &Observation) -> BaseMatch {
    let read = obs.items().binary_search(path).is_ok();
    if let Observation::Omission { unchanged, .. } = obs
        && !read
        && unchanged.binary_search(path).is_err()
    {
        return BaseMatch::NotKnown(gap(step, Reason::PartUnread));
    }
    if read == matches!(issue, Issue::Undeclared) {
        BaseMatch::There
    } else {
        BaseMatch::NotThere
    }
}
fn report(out: &mut Answers<'_>, step: &str, path: &String, issue: Issue, old: &[Observation]) {
    let place = Place::project().named(&format!("{step}:{path}"));
    let text = match issue {
        Issue::Unused => "declared input was unused in this build",
        Issue::Undeclared if matches!(old.first(), Some(Observation::Omission { .. })) => {
            "removing this undeclared input changed the build"
        }
        Issue::Undeclared => "build read an undeclared input",
    };
    let mut finding = Finding::new(place, text.to_owned());
    finding.at_base = old.iter().map(|o| previous(step, path, issue, o)).collect();
    out.finding(ROW, finding);
}

pub(super) fn matches_at_bases(old: &[Observation], key: &String) -> Vec<BaseMatch> {
    old.iter()
        .map(|obs| {
            if obs.items().binary_search(key).is_ok() {
                BaseMatch::There
            } else {
                BaseMatch::NotThere
            }
        })
        .collect()
}
fn setup(
    out: &mut Answers<'_>,
    step: &str,
    allowed: &[String],
    changes: &[String],
    old: &[Observation],
) {
    let due = changes.iter().filter(|s| {
        !s.strip_prefix("restart:").is_some_and(|event| {
            allowed
                .binary_search_by(|name| name.as_str().cmp(event))
                .is_ok()
        })
    });
    let n = due.clone().count();
    let noun = if n == 1 { "change" } else { "changes" };
    for key in due {
        let place = Place::project().named(&format!("{step}:{key}"));
        let mut finding = Finding::new(place, format!("{n} {noun} on the second setup run"));
        finding.at_base = matches_at_bases(old, key);
        out.finding(SETUP, finding);
    }
}

fn compare(out: &mut Answers<'_>, step: &str, declared: &[String], records: &[Observation]) {
    let Some((head, old)) = records.split_first() else {
        out.unresolved_item(ROW, gap(step, Reason::NotReported));
        return;
    };
    if let Observation::Drift { .. } = head {
        return drift::compare(out, step, declared, head, old);
    }
    if let Observation::Plan { changes, .. } = head {
        return plans::compare(out, step, declared, changes, old);
    }
    if let Observation::Setup { changes, .. } = head {
        return setup(out, step, declared, changes, old);
    }
    for path in head.items() {
        if declared.binary_search(path).is_err() {
            report(out, step, path, Issue::Undeclared, old);
        }
    }
    if let Observation::Reads { used } = head {
        for path in declared {
            if used.binary_search(path).is_err() {
                report(out, step, path, Issue::Unused, old);
            }
        }
    } else {
        // Even identical outputs cannot prove that a file was never read.
        out.unresolved_item(
            ROW,
            gap(&format!("{step}:complete reads"), Reason::PartUnread),
        );
    }
}

// Reserve from the shared balance without stopping unrelated checks
// when this report alone is too large. A deadline still stops the unit.
fn charge(work: &crate::engine::Work, steps: u64) -> Result<(), Reason> {
    if steps > work.left() {
        return Err(Reason::WorkLimit);
    }
    work.draw(steps)
}

pub(super) fn measure(
    row: MeasureId,
    view: &View<'_>,
    out: &mut Answers<'_>,
) -> Result<(), Reason> {
    out.looked(row, 0);
    let bases = view.base_declared()?;
    let work = view.work();
    charge(
        work,
        bases
            .iter()
            .flat_map(|b| declared(b, row))
            .map(|(_, items)| 1 + items.len() as u64)
            .sum(),
    )?;
    let limits = steps(bases, row)?;
    let mut data = super::records(view, row, &limits, |_, fact| parse(row, fact, bases.len()))?;
    let observations = data
        .values()
        .filter_map(|result| result.as_ref().ok())
        .flatten();
    let cost = observations.map(|r| match r {
        Observation::Drift { changes, .. } => {
            1 + changes
                .iter()
                .map(|key| 1 + key.len() as u64 / 64)
                .sum::<u64>()
        }
        Observation::Reads { used }
        | Observation::Plan { changes: used, .. }
        | Observation::Setup { changes: used, .. } => 1 + used.len() as u64,
        Observation::Omission { used, unchanged } => 1 + (used.len() + unchanged.len()) as u64,
    });
    charge(work, cost.sum())?;
    for (index, (step, rule)) in limits.into_iter().enumerate() {
        let pair =
            rule.and_then(|files| Ok((files, data.remove(step).ok_or(Reason::NotReported)??)));
        match pair {
            Ok((files, records)) => {
                out.looked(row, 1);
                compare(out, step, &files, &records);
            }
            Err(why) => {
                let missing = if BuildInput::valid_step(step) {
                    gap(step, why)
                } else {
                    gap(&format!("invalid step {}", index + 1), why)
                };
                out.unresolved_item(row, missing);
            }
        }
    }
    out.weighed(row);
    Ok(())
}
