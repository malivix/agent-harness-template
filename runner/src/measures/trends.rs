//! Compare only exact readings of the same quantity and check.
use super::{MeasureId, View};
use crate::engine::answer::Reason;
/// Use only the most recent twenty exact readings of the same quantity.
pub(super) fn comparison(
    id: MeasureId,
    range: std::ops::RangeInclusive<f64>,
    view: &View<'_>,
    name: &str,
    now: f64,
) -> Result<String, Reason> {
    summary(id, range, view, name, now, false)
}

/// Include the observed population spread for distribution comparisons.
pub(super) fn with_spread(
    id: MeasureId,
    range: std::ops::RangeInclusive<f64>,
    view: &View<'_>,
    name: &str,
    now: f64,
) -> Result<String, Reason> {
    summary(id, range, view, name, now, true)
}

fn summary(
    id: MeasureId,
    range: std::ops::RangeInclusive<f64>,
    view: &View<'_>,
    name: &str,
    now: f64,
    spread: bool,
) -> Result<String, Reason> {
    let Some(history) = view
        .runs()
        .ok()
        .and_then(|runs| runs.past.as_ref().ok())
        .and_then(|past| past.values.as_ref().ok())
    else {
        return Ok(String::new());
    };
    let (mut sum, mut count) = (0.0, 0);
    let mut prior = [0.0; 20];
    for run in history.iter().rev() {
        view.work().draw(1 + run.values.len() as u64)?;
        if run.kind != "value" || run.check != "scheduled" {
            continue;
        }
        let mut matches = run
            .values
            .iter()
            .filter(|(row, item, _)| row == id.0 && item == name);
        let Some((_, _, data)) = matches.next() else {
            continue;
        };
        let Some(value) = data["number"].as_f64() else {
            break;
        };
        if matches.next().is_some() || data["bound"] != "exact" || !range.contains(&value) {
            break;
        }
        sum += value;
        prior[count] = value;
        count += 1;
        if count == 20 {
            let mean = sum / 20.0;
            if !mean.is_finite() || !(now - mean).is_finite() {
                return Ok(String::new());
            }
            let extra = if spread {
                let variance = prior.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / 20.0;
                format!(", standard deviation {:.4}", variance.sqrt())
            } else {
                String::new()
            };
            return Ok(format!(
                " Mean of 20 earlier values {mean:.4}, change {:+.4}{extra}.",
                now - mean
            ));
        }
    }
    Ok(String::new())
}
