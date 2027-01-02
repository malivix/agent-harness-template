//! Compare only exact readings of the same quantity and check.
use super::{MeasureId, View};
use crate::engine::answer::Reason;

/// Keep long feature labels out of the bounded history while retaining their identity.
pub(crate) fn history_item(id: MeasureId, name: &str) -> std::borrow::Cow<'_, str> {
    if id.0 == "distribution-distance" && name.len() > 64 {
        std::borrow::Cow::Owned(crate::sha256::hex(name.as_bytes()))
    } else {
        std::borrow::Cow::Borrowed(name)
    }
}

/// Use only the most recent twenty exact readings of the same quantity.
pub(super) fn comparison(
    id: MeasureId,
    range: std::ops::RangeInclusive<f64>,
    view: &View<'_>,
    name: &str,
    now: f64,
) -> Result<String, Reason> {
    summary(id, range, view, (name, now), Detail::Change)
}

/// Include the observed population spread for distribution comparisons.
pub(super) fn with_spread(
    id: MeasureId,
    range: std::ops::RangeInclusive<f64>,
    view: &View<'_>,
    name: &str,
    now: f64,
) -> Result<String, Reason> {
    summary(id, range, view, (name, now), Detail::Spread)
}

#[derive(Clone, Copy)]
enum Detail {
    Change,
    Spread,
}

fn summary(
    id: MeasureId,
    range: std::ops::RangeInclusive<f64>,
    view: &View<'_>,
    (name, now): (&str, f64),
    detail: Detail,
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
    let key = history_item(id, name);
    let mut prior = [0.0; 20];
    for run in history.iter().rev() {
        view.work().draw(1 + run.values.len() as u64)?;
        if run.kind != "value" || run.check != "scheduled" {
            continue;
        }
        let mut matches = run
            .values
            .iter()
            .filter(|(row, item, _)| row == id.0 && item == key.as_ref());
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
            let extra = if matches!(detail, Detail::Spread) {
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
