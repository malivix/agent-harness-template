//! Match each project input to a step whose declaration predates the change.
use super::{Answers, Declared, EvidenceFact, MeasureId, Place, Reason, View, gap, whole_number};
use crate::adapters::Observation;
use crate::config::declared::BuildInput;
use crate::engine::answer::{BaseMatch, Finding};
use std::collections::BTreeMap;

pub(super) const ROW: MeasureId = MeasureId("undeclared-build-inputs");
type Steps<'a> = BTreeMap<&'a str, Result<&'a [String], Reason>>;

fn steps(bases: &[Declared]) -> Result<Steps<'_>, Reason> {
    if bases.is_empty() {
        return Err(Reason::NoMergeBase);
    }
    let mut common = Steps::new();
    for (index, base) in bases.iter().enumerate() {
        let mut here = Steps::new();
        for step in &base.build_inputs {
            let paths = (BuildInput::valid_step(&step.step) && BuildInput::paths(&step.inputs))
                .then_some(step.inputs.as_slice())
                .ok_or(Reason::UnknownForm);
            here.entry(&step.step)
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
                if here.get(key) != Some(value) {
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

pub(crate) fn input_items(bases: &[Declared]) -> Vec<String> {
    steps(bases)
        .unwrap_or_default()
        .into_iter()
        .filter(|(_, r)| r.is_ok())
        .map(|(k, _)| k.to_owned())
        .collect()
}

fn parse(fact: &EvidenceFact, bases: usize) -> Result<Vec<Observation>, Reason> {
    let bad = Reason::UnknownForm;
    super::check_unit(fact, "inputs")?;
    if fact.base.is_some() || whole_number(fact.value) != Some(1) {
        return Err(bad);
    }
    let data: Vec<Observation> =
        serde_json::from_str(fact.text.as_deref().ok_or(bad)?).map_err(|_error| bad)?;
    if data.len() != bases + 1 {
        return Err(Reason::NoBaseReport);
    }
    let kind = std::mem::discriminant(&data[0]);
    if data
        .iter()
        .any(|o| !o.valid() || std::mem::discriminant(o) != kind)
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
    let read = obs.used().binary_search(path).is_ok();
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

fn compare(out: &mut Answers<'_>, step: &str, declared: &[String], records: &[Observation]) {
    let Some((head, old)) = records.split_first() else {
        out.unresolved_item(ROW, gap(step, Reason::NotReported));
        return;
    };
    for path in head.used() {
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

pub(super) fn measure(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    out.looked(ROW, 0);
    let bases = view.base_declared()?;
    // This comparison runs last. Use only the remaining work, but keep
    // exhaustion local so completed size and target checks still count.
    let work = view.work().part(view.work().left());
    work.draw(
        bases
            .iter()
            .flat_map(|b| &b.build_inputs)
            .map(|d| 1 + d.inputs.len() as u64)
            .sum(),
    )?;
    let limits = steps(bases)?;
    let mut data = super::records(view, ROW, &limits, |_, fact| parse(fact, bases.len()))?;
    for records in data.values().filter_map(|result| result.as_ref().ok()) {
        work.draw(
            records
                .iter()
                .map(|r| match r {
                    Observation::Reads { used } => 1 + used.len() as u64,
                    Observation::Omission { used, unchanged } => {
                        1 + (used.len() + unchanged.len()) as u64
                    }
                })
                .sum(),
        )?;
    }
    for (index, (step, rule)) in limits.into_iter().enumerate() {
        let pair =
            rule.and_then(|files| Ok((files, data.remove(step).ok_or(Reason::NotReported)??)));
        match pair {
            Ok((files, records)) => {
                out.looked(ROW, 1);
                compare(out, step, files, &records);
            }
            Err(why) => {
                let missing = if BuildInput::valid_step(step) {
                    gap(step, why)
                } else {
                    gap(&format!("invalid step {}", index + 1), why)
                };
                out.unresolved_item(ROW, missing);
            }
        }
    }
    out.weighed(ROW);
    Ok(())
}
