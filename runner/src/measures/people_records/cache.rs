//! Separate how often checks reuse a pass from how often fresh runs disagree.
use crate::engine::answer::{Amount, Place, Reason, Rests, Sides, Value};
use crate::ledger::CacheProbe;
use crate::measures::{Answers, MeasureId, View, mutation};
use crate::sha256;
use std::collections::{BTreeMap, HashSet};

pub(super) const ROW: MeasureId = MeasureId("cache-false-reuse");

fn identifier(name: &str) -> bool {
    !name.trim().is_empty() && name.len() <= 256 && !name.contains(['\n', '\r'])
}

fn selected(group: &CacheProbe) -> Option<&str> {
    let order =
        |step: &&str| sha256::digest(format!("{}\n{}\n{step}", group.seed, group.group).as_bytes());
    group
        .steps
        .iter()
        .filter(|(_, hit)| *hit)
        .map(|(step, _)| step.as_str())
        .min_by_key(order)
}

fn disagreement(group: &CacheProbe) -> Option<bool> {
    let [first, second] = group.fresh.as_slice() else {
        return None;
    };
    if first.result != second.result
        || group.tree.trim().is_empty()
        || group.inputs.trim().is_empty()
        || group.tool.trim().is_empty()
    {
        return None;
    }
    let step = selected(group)?;
    for run in &group.fresh {
        if run.reused
            || run.step != step
            || run.tree != group.tree
            || run.tool != group.tool
            || run.inputs != group.inputs
            || !identifier(&run.attempt)
        {
            return None;
        }
    }
    match first.result.as_str() {
        "clean" => Some(false),
        "fail" => Some(true),
        _ => None,
    }
}

#[derive(Default)]
struct Counts {
    steps: u32,
    hits: u32,
    paired: u32,
    stale: u32,
    open: u32,
}

impl Counts {
    fn show(&self, out: &mut Answers<'_>) -> Result<(), Reason> {
        out.completed_test(
            ROW,
            "cache",
            BTreeMap::from([
                ("steps", self.steps as usize),
                ("reused", self.hits as usize),
                ("paired", self.paired as usize),
                ("disagreements", self.stale as usize),
                ("open", self.open as usize),
            ]),
        );
        if self.paired == 0 {
            return Err(Reason::NotRecorded);
        }
        let stale = f64::from(self.stale);
        let all = f64::from(self.paired);
        let upper = mutation::wilson(stale, all).1;
        let place = Place::project().named("false reuse");
        let value = Sides::head(Value::exact(Amount::Number(stale / all)));
        out.value(ROW, place.clone(), value, Rests::OnPlace);
        out.explain(ROW,&place,format!("Reused {} of {} steps. Both fresh runs failed in {} of {} samples. 95% Wilson upper limit {upper:.4}. {} unresolved.",self.hits,self.steps,self.stale,self.paired,self.open));
        let hits = Place::project().named("reuse share");
        out.informational(ROW, &hits);
        let hit_rate = f64::from(self.hits) / f64::from(self.steps);
        out.value(
            ROW,
            hits,
            Sides::head(Value::exact(Amount::Number(hit_rate))),
            Rests::OnPlace,
        );
        Ok(())
    }
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let past = view.runs()?.past.as_ref().map_err(|why| *why)?;
    let probes = past.probes.as_ref().map_err(|why| *why)?;
    let mut groups = HashSet::new();
    let mut counts = Counts::default();
    out.looked(ROW, probes.len() as u64);
    for group in probes {
        view.work()
            .draw(1 + group.steps.len() as u64 + group.fresh.len() as u64)?;
        if !identifier(&group.group)
            || !groups.insert(&group.group)
            || probes.first().is_some_and(|one| one.seed != group.seed)
        {
            return Err(Reason::NotRecorded);
        }
        let mut steps = HashSet::new();
        let before = counts.hits;
        for (step, hit) in &group.steps {
            if !identifier(step) || !steps.insert(step) {
                return Err(Reason::NotRecorded);
            }
            counts.steps += 1;
            counts.hits += u32::from(*hit);
        }
        if counts.hits == before {
            if !group.fresh.is_empty() {
                return Err(Reason::NotRecorded);
            }
            continue;
        }
        for run in &group.fresh {
            if !groups.insert(&run.attempt) {
                return Err(Reason::NotRecorded);
            }
        }
        if let Some(stale) = disagreement(group) {
            counts.paired += 1;
            counts.stale += u32::from(stale);
        } else {
            counts.open += 1;
        }
    }
    counts.show(out)
}
