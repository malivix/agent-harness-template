//! How long the runs took.

use std::collections::BTreeSet;

use crate::engine::answer::{Amount, Place, Reason, Rests, Sides, Value};
use crate::ledger::Entry;
use crate::measures::{Answers, MeasureId, PastRuns, StepWay, View};

pub(super) const WAIT: MeasureId = MeasureId("local-wait");
pub(super) const SPAN: MeasureId = MeasureId("check-graph-span");
pub(super) const BUILD: MeasureId = MeasureId("build-time");

/// So many of the last runs count: enough for a percentile, and few enough to follow a change.
const LAST: usize = 50;

/// Fewer runs say nothing about the usual one.
const ENOUGH: usize = 20;

/// The runs that an agent waits for: `harness verify` without the name of a step.
fn plain(past: &PastRuns) -> impl DoubleEndedIterator<Item = &Entry> {
    let runs = past.runs.iter();
    runs.filter(|run| run.check == "fast" && run.wall_ms.is_some())
}

/// The nearest rank of `percent` among `rising`.
fn rank(rising: &[u64], percent: usize) -> Option<u64> {
    let at = (rising.len() * percent).div_ceil(100);
    rising.get(at.checked_sub(1)?).copied()
}

fn say(out: &mut Answers<'_>, row: MeasureId, name: &str, ms: u64) {
    // A day has fewer milliseconds than a float has digits.
    let seconds = f64::from(u32::try_from(ms).unwrap_or(u32::MAX)) / 1000.0;
    let value = Sides::head(Value::exact(Amount::Number(seconds)));
    out.value(row, Place::project().named(name), value, Rests::OnPlace);
}

/// The usual wait and the long one.
pub(super) fn wait(_: &View<'_>, past: &PastRuns, out: &mut Answers<'_>) -> Result<(), Reason> {
    let last = plain(past).rev().take(LAST);
    let mut waits: Vec<u64> = last.filter_map(|run| run.wall_ms).collect();
    out.looked(WAIT, waits.len() as u64);
    if waits.len() < ENOUGH {
        return Err(Reason::TooFewValues);
    }
    waits.sort_unstable();
    for (name, percent) in [("median", 50), ("95th percentile", 95)] {
        if let Some(ms) = rank(&waits, percent) {
            say(out, WAIT, name, ms);
        }
    }
    Ok(())
}

/// The configured ID of a step, which all its units share.
fn base(id: &str) -> &str {
    id.split_once('@').map_or(id, |(id, _)| id)
}

/// The time of each step in the order of the plan, when each one ran: the units of a step follow
/// each other. `None` for a run that used an earlier pass.
fn whole(run: &Entry) -> Option<Vec<(&str, u64)>> {
    let mut times: Vec<(&str, u64)> = Vec::new();
    for (id, ms) in &run.step_ms {
        match times.last_mut() {
            Some((last, sum)) if *last == base(id) => *sum += ms,
            _ => times.push((base(id), *ms)),
        }
    }
    let known: BTreeSet<&str> = times.iter().map(|(id, _)| *id).collect();
    let is_whole = run.steps.iter().all(|(id, _)| known.contains(base(id)));
    (is_whole && !times.is_empty()).then_some(times)
}

/// The time that the last whole run would take with a core for each step. The order is the one of
/// `commands/verify/schedule.rs`: checks, then the programs that run beside each other, then the
/// other checks, and a program without `parallel = true` between two such stretches.
pub(super) fn span(_: &View<'_>, past: &PastRuns, out: &mut Answers<'_>) -> Result<(), Reason> {
    let times = plain(past).rev().take(LAST).find_map(whole);
    let times = times.ok_or(Reason::NotRecorded)?;
    out.looked(SPAN, times.len() as u64);
    let mut sum = 0;
    // The longest check before, program, and check after.
    let mut stretch = [0; 3];
    let mut has_program = false;
    for (id, ms) in times {
        let way = past.steps.get(id).copied().unwrap_or(StepWay::Check);
        let part = match way {
            StepWay::Alone | StepWay::Build => {
                sum += ms + stretch.iter().sum::<u64>();
                (stretch, has_program) = ([0; 3], false);
                continue;
            }
            StepWay::Beside => {
                has_program = true;
                1
            }
            StepWay::Check => usize::from(has_program) * 2,
        };
        if let Some(longest) = stretch.get_mut(part) {
            *longest = ms.max(*longest);
        }
    }
    say(out, SPAN, "longest path", sum + stretch.iter().sum::<u64>());
    Ok(())
}

/// The last time of each step that only builds. A new build folder costs far more than one that is
/// there, and another compiler builds all again, so each kind has its own item.
pub(super) fn build(_: &View<'_>, past: &PastRuns, out: &mut Answers<'_>) -> Result<(), Reason> {
    let steps = past.steps.iter().filter(|(_, way)| **way == StepWay::Build);
    let steps: Vec<&String> = steps.map(|(id, _)| id).collect();
    if steps.is_empty() {
        return Err(Reason::NoBuildStep);
    }
    let mut said = BTreeSet::new();
    for run in past.runs.iter().rev() {
        let kind = match run.cold {
            Some(true) => "cold",
            Some(false) => "warm",
            None => "cold or warm",
        };
        let times = run.step_ms.iter();
        for (id, ms) in times.filter(|(id, _)| steps.iter().any(|own| *own == base(id))) {
            let mut name = format!("{id}, {kind}");
            if let Some(tool) = &run.tool {
                name.push_str(", ");
                name.push_str(tool);
            }
            out.looked(BUILD, 1);
            // The newest run comes first. An older compiler is gone.
            let is_first = said.insert((id, kind));
            if is_first {
                say(out, BUILD, &name, *ms);
            }
        }
    }
    if said.is_empty() {
        return Err(Reason::NotRecorded);
    }
    Ok(())
}
