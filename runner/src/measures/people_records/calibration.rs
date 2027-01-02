//! Compare blind verdicts with independently established labels.
use super::{Answers, MeasureId, View, report};
use crate::engine::answer::{Place, Reason, Rests};
use crate::measures::{Crossing, mutation::wilson};
use std::collections::{BTreeMap, HashMap};

pub(super) const ROW: MeasureId = MeasureId("reviewer-calibration");
const NAME: &str = "informedness";

/// Newcombe's difference of independent proportions using Wilson limits.
fn interval(hits: u32, faults: u32, alarms: u32, clean: u32) -> (f64, f64, f64) {
    let hits = f64::from(hits);
    let faults = f64::from(faults);
    let alarms = f64::from(alarms);
    let clean = f64::from(clean);
    let sensitivity = hits / faults;
    let rate = alarms / clean;
    let (hit_low, hit_high) = wilson(hits, faults);
    let (false_low, false_high) = wilson(alarms, clean);
    let j = sensitivity - rate;
    (
        j,
        j - (sensitivity - hit_low).hypot(false_high - rate),
        j + (hit_high - sensitivity).hypot(rate - false_low),
    )
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let set = report(view)?
        .calibration
        .as_ref()
        .filter(|s| s.held_out && s.complete && s.labels.len() == s.verdicts.len())
        .ok_or(Reason::NotRecorded)?;
    let mut labels = HashMap::new();
    for (id, truth) in &set.labels {
        view.work().draw(1)?;
        if id.trim().is_empty() || labels.insert(id.trim(), *truth).is_some() {
            return Err(Reason::NotRecorded);
        }
    }
    let mut classes = [0u32; 2];
    let mut flags = [0u32; 2];
    for (id, flag) in &set.verdicts {
        view.work().draw(1)?;
        let class = usize::from(labels.remove(id.trim()).ok_or(Reason::NotRecorded)?);
        classes[class] += 1;
        flags[class] += u32::from(*flag);
    }
    let [clean, faults] = classes;
    let [alarms, hits] = flags;
    if clean < 2 || faults < 2 {
        return Err(Reason::NotRecorded);
    }
    let (j, low, high) = interval(hits, faults, alarms, clean);
    out.looked(ROW, set.labels.len() as u64);
    out.completed_test(
        ROW,
        "held out",
        BTreeMap::from([
            ("hits", hits as usize),
            ("faults", faults as usize),
            ("false_alarms", alarms as usize),
            ("clean", clean as usize),
        ]),
    );
    let (crossing, advice) = if low > 0.0 {
        (Crossing::Within, "The lower limit is above zero.")
    } else {
        (Crossing::Beyond, "Use the verdict for information only.")
    };
    out.derived_result(ROW, &Place::project().named(NAME), crossing);
    out.estimate(ROW, (NAME, j), Rests::OnPlace, format!("Caught {hits} of {faults} faults. Flagged {alarms} of {clean} clean examples. 95% Wilson difference interval [{low:.4}, {high:.4}]. {advice}"));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::interval;
    #[test]
    fn small_samples_have_wide_limits() {
        let (_, low, high) = interval(2, 2, 0, 2);
        assert!((low - 0.070).abs() < 0.001 && (high - 1.0).abs() < 0.001);
        let (_, imperfect, _) = interval(2, 2, 1, 2);
        assert!((imperfect + 0.273).abs() < 0.001);
    }
}
