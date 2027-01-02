//! A finding mark does not decide whether a change was right.
use std::collections::{BTreeMap, HashSet};

use crate::engine::answer::{Amount, Place, Reason, Rests, Sides, Value};
use crate::ledger::{Class, verdicts::Marker};
use crate::measures::{Answers, MeasureId, View, mutation};

pub(super) const ROW: MeasureId = MeasureId("false-stops");

/// Each observed step and tree has one outcome even when a run was repeated.
#[derive(Default)]
struct Counts {
    right: u32,
    wrong: u32,
    open: u32,
    repairs: u32,
}

impl Counts {
    fn show(&self, step: &str, out: &mut Answers<'_>) {
        out.completed_test(
            ROW,
            step,
            BTreeMap::from([
                ("right", self.right as usize),
                ("false_stops", self.wrong as usize),
                ("unmarked", self.open as usize),
                ("repairs", self.repairs as usize),
            ]),
        );
        let place = Place::project().named(step);
        if self.right == 0 {
            out.unresolved_item(ROW, place.gap(Reason::NotRecorded));
            return;
        }
        let (part, all) = (f64::from(self.wrong), f64::from(self.right));
        let (low, high) = mutation::wilson(part, all);
        let value = Sides::head(Value::exact(Amount::Number(part / all)));
        out.value(ROW, place.clone(), value, Rests::OnPlace);
        out.explain(ROW, &place, format!("Stopped {} of {} changes the owner judged right. 95% Wilson interval [{low:.4}, {high:.4}]. {} stops unresolved.", self.wrong, self.right, self.open));
    }
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let past = view.runs()?.past.as_ref().map_err(|why| *why)?;
    out.looked(ROW, past.runs.len() as u64);
    if past.damaged != 0 {
        return Err(Reason::PartUnread);
    }
    let decisions = past.judgments.as_ref().map_err(|why| *why)?;
    let mut right = HashSet::new();
    let mut repair = HashSet::new();
    for item in decisions {
        view.work().draw(1)?;
        if item.by == Marker::Owner {
            let set = if item.right { &mut right } else { &mut repair };
            set.insert((&item.check, &item.tree));
        }
    }
    let mut checked = HashSet::new();
    let mut stopped = HashSet::new();
    let mut checks = BTreeMap::<&str, Counts>::new();
    for run in &past.runs {
        view.work()
            .draw(1 + run.steps.len() as u64 + run.completed_stops.len() as u64)?;
        let Some(tree) = run.tree.as_ref().filter(|id| !id.trim().is_empty()) else {
            continue;
        };
        if run.kind != "run" || run.class != Class::Run || run.wall_ms.is_none() {
            continue;
        }
        let completed: HashSet<_> = run.completed_stops.iter().collect();
        for (step, end) in &run.steps {
            let judged = matches!(end.as_str(), "clean" | "findings")
                || (end == "fail" && completed.contains(step));
            if step.trim().is_empty() || !judged {
                continue;
            }
            let key = (step, tree);
            let accepted = right.contains(&key);
            let rejected = repair.contains(&key);
            if accepted && !rejected && checked.insert(key) {
                checks.entry(step).or_default().right += 1;
            }
            if end == "fail" && stopped.insert(key) {
                let counts = checks.entry(step).or_default();
                match (accepted, rejected) {
                    (true, false) => counts.wrong += 1,
                    (false, true) => counts.repairs += 1,
                    _ => counts.open += 1,
                }
            }
        }
    }
    if checks.is_empty() {
        return Err(Reason::NotRecorded);
    }
    for (step, counts) in checks {
        counts.show(step, out);
    }
    Ok(())
}
