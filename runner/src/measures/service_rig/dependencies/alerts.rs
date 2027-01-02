//! Check observed alert firings against a local test clock and its recorded series.
use super::{
    ALERT, Answers, BTreeMap, BTreeSet, Fault, Finding, Model, Place, Reason, View, service_label,
};
use crate::adapters::Monitor;
use crate::config::declared::CallAlert;

enum Signal {
    Hidden,
    Visible,
    Missed,
}

fn valid(rule: &CallAlert) -> bool {
    service_label(&rule.name)
        && service_label(&rule.metric)
        && rule.minimum > 0
        && rule.samples > 0
        && rule.step_ms > 0
        && rule.window_ms > 0
        && rule.objective_ms > 0
        && rule.window_ms.is_multiple_of(rule.step_ms)
        && rule.samples <= rule.window_ms / rule.step_ms
}

fn evaluate(rule: &CallAlert, m: &Monitor) -> Option<Signal> {
    if !m.complete {
        return None;
    }
    if m.metric != rule.metric || m.points.first()?[1] >= rule.minimum {
        return None;
    }
    let mut streak = 0u32;
    let mut due = None;
    let mut finished = false;
    for (i, &[time, value]) in m.points.iter().enumerate() {
        if u32::try_from(i).ok()?.checked_mul(rule.step_ms)? != time {
            return None;
        }
        if value >= rule.minimum {
            streak += 1;
        } else {
            streak = 0;
        }
        if streak == rule.samples && due.is_none() {
            due = Some(time);
        }
        if time == rule.window_ms {
            finished = true;
            break;
        }
    }
    if !finished {
        return None;
    }
    if m.retried && m.valid? && m.elapsed_ms <= rule.objective_ms {
        return Some(Signal::Hidden);
    }
    let fired = due.is_some_and(|at| {
        m.alerts
            .iter()
            .any(|(label, time)| *label == rule.name && (at..=rule.window_ms).contains(time))
    });
    Some(if fired {
        Signal::Visible
    } else {
        Signal::Missed
    })
}

#[derive(Default)]
struct Counts {
    visible: usize,
    missed: usize,
    hidden: usize,
    unknown: usize,
}

fn observe(model: &Model<'_>, rule: &CallAlert, fault: Fault) -> Counts {
    let edge = (rule.caller.as_str(), rule.to.as_str());
    let mut counts = Counts::default();
    let attempts = model.tries.get(&(edge, fault)).into_iter().flatten();
    for attempt in attempts.filter(|a| a.reached()) {
        match attempt.monitor.as_ref().and_then(|m| evaluate(rule, m)) {
            Some(Signal::Visible) => counts.visible += 1,
            Some(Signal::Missed) => counts.missed += 1,
            Some(Signal::Hidden) => counts.hidden += 1,
            None => counts.unknown += 1,
        }
    }
    if counts.visible + counts.missed + counts.hidden + counts.unknown == 0 {
        counts.unknown = 1;
    }
    counts
}

pub(super) fn check(
    view: &View<'_>,
    out: &mut Answers<'_>,
    now: &Model<'_>,
    history: &[Model<'_>],
) -> Result<(), Reason> {
    let mut seen = BTreeSet::new();
    for rule in &view.declared()?.call_alerts {
        let edge = (rule.caller.as_str(), rule.to.as_str());
        if !now.calls.contains_key(&edge) {
            if history.iter().any(|old| old.calls.contains_key(&edge)) {
                continue;
            }
            return Err(Reason::UnclearLink);
        }
        if !valid(rule) || !seen.insert(edge) {
            return Err(Reason::UnclearLink);
        }
        for fault in Fault::ALL {
            let name = format!("{} to {} {}", rule.caller, rule.to, fault.label());
            let place = Place::default().named(&name);
            let c = observe(now, rule, fault);
            out.completed_test(
                ALERT,
                &name,
                BTreeMap::from([
                    ("visible", c.visible),
                    ("missed", c.missed),
                    ("recovered", c.hidden),
                    ("unresolved", c.unknown),
                ]),
            );
            if c.unknown > 0 {
                out.unresolved_item(ALERT, place.gap(Reason::ReportCut));
            }
            if c.missed > 0 {
                out.finding(ALERT,Finding::new(place,format!("The {} alert did not match the recorded signal within {} ms in {} runs.",rule.name,rule.window_ms,c.missed)));
            }
        }
    }
    if seen.is_empty() {
        return Err(Reason::NothingDeclared);
    }
    Ok(())
}
