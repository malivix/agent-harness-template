//! Which fast passes hid a test that failed repeatedly on the same files?

use std::collections::{BTreeMap, HashMap, HashSet};

use crate::engine::answer::{Amount, Place, Reason, Rests, Sides, Value};
use crate::ledger::{Class, Entry};
use crate::measures::{Answers, MeasureId, View, mutation, trends::History};

pub(super) const ROW: MeasureId = MeasureId("missed-by-fast-check");
const SHARE: &str = "miss share";

/// Keep the first attempt for each failed test. Retries within it count once.
#[derive(Default)]
struct Tree<'a> {
    fast_pass: bool,
    full_runs: usize,
    repeated: bool,
    first: HashMap<(&'a str, &'a str), &'a str>,
}

impl<'a> Tree<'a> {
    fn record(&mut self, run: &'a Entry) {
        let mut failed = HashSet::new();
        let mut passed = false;
        for (step, end) in &run.steps {
            if step.trim().is_empty() {
                return;
            }
            match end.as_str() {
                "clean" | "findings" => passed = true,
                "report" => (),
                "fail" => {
                    failed.insert(step);
                }
                _ => return,
            }
        }
        if failed.is_empty() {
            if passed && run.failures.is_none() {
                self.fast_pass |= run.check == "fast";
                self.full_runs += usize::from(run.check == "full");
            }
            return;
        }
        let Some(ids) = &run.failures else { return };
        if run.check != "full" || ids.attempt.trim().is_empty() {
            return;
        }
        let mut seen = HashSet::new();
        for (step, name) in &ids.tests {
            if !failed.contains(step) || name.trim().is_empty() {
                return;
            }
            seen.insert(step);
        }
        if seen.len() != failed.len() {
            return;
        }
        self.full_runs += 1;
        for (step, name) in &ids.tests {
            let first = self.first.entry((step, name)).or_insert(&ids.attempt);
            self.repeated |= *first != ids.attempt;
        }
    }
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let past = view.runs()?.past.as_ref().map_err(|why| *why)?;
    out.looked(ROW, past.runs.len() as u64);
    if past.damaged != 0 {
        return Err(Reason::PartUnread);
    }
    let mut trees = HashMap::<&str, Tree<'_>>::new();
    for run in &past.runs {
        let size = run.failures.as_ref().map_or(0, |ids| ids.tests.len());
        view.work().draw(1 + run.steps.len() as u64 + size as u64)?;
        if run.kind != "run" || run.class != Class::Run || run.wall_ms.is_none() {
            continue;
        }
        if let Some(tree) = run.tree.as_deref().filter(|id| !id.trim().is_empty()) {
            trees.entry(tree).or_default().record(run);
        }
    }
    let paired = trees
        .values()
        .filter(|tree| tree.fast_pass && tree.full_runs > 0);
    let all = paired.clone().count();
    let misses = paired.filter(|tree| tree.repeated).count();
    if all == 0 {
        return Err(Reason::NotRecorded);
    }
    let number = |n| {
        u32::try_from(n)
            .map(f64::from)
            .map_err(|_overflow| Reason::TooLarge)
    };
    let (m, n) = (number(misses)?, number(all)?);
    let share = m / n;
    let upper = mutation::wilson(m, n).1;
    let history = History::read(ROW, view, [SHARE])?.with_spread(ROW, SHARE, 0.0..=1.0, share);
    let place = Place::project().named(SHARE);
    let value = Sides::head(Value::exact(Amount::Number(share)));
    out.value(ROW, place.clone(), value, Rests::OnPlace);
    out.completed_test(
        ROW,
        "trees",
        BTreeMap::from([("paired", all), ("misses", misses)]),
    );
    out.explain(
        ROW,
        &place,
        format!("{misses} of {all} fast passes. 95% Wilson upper limit {upper:.4}.{history}"),
    );
    Ok(())
}
