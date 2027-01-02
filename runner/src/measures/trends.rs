//! Compare only exact readings of the same quantity and check.
use super::{MeasureId, View};
use crate::engine::answer::Reason;

/// Keep long feature labels out of the bounded history while retaining their identity.
pub(crate) fn history_item(id: MeasureId, name: &str) -> std::borrow::Cow<'_, str> {
    if id.0 == "lighthouse-score"
        && let Some((state, metric)) = name.rsplit_once(" / ")
    {
        return std::borrow::Cow::Owned(format!(
            "{} / {metric}",
            crate::sha256::hex(state.as_bytes())
        ));
    }
    if matches!(
        id.0,
        "distribution-distance"
            | "apdex"
            | "cache-hit-ratio"
            | "lead-time-frequency"
            | "change-fail-rate"
            | "failed-deploy-recovery"
            | "broken-main-time"
            | "alert-precision-recall"
            | "log-power-growth-models"
            | "exponential-growth-models"
    ) && name.len() > 64
    {
        std::borrow::Cow::Owned(crate::sha256::hex(name.as_bytes()))
    } else {
        std::borrow::Cow::Borrowed(name)
    }
}

/// Read the ledger once for all requested names. A malformed or repeated value
/// interrupts only that series, even when other quantities share the same run.
#[derive(Default)]
pub(super) struct History<'a> {
    items: std::collections::BTreeMap<std::borrow::Cow<'a, str>, Series>,
}

#[derive(Default)]
struct Series {
    values: Vec<f64>,
    last: Option<usize>,
    invalid: bool,
}

impl Series {
    fn record(&mut self, index: usize, number: Option<f64>) {
        if self.last == Some(index) {
            self.invalid = true;
        } else if !self.finished() {
            self.last = Some(index);
            match number {
                Some(n) => self.values.push(n),
                None => self.invalid = true,
            }
        }
    }

    fn finished(&self) -> bool {
        self.invalid || self.values.len() == 20
    }
}

impl<'a> History<'a> {
    pub(super) fn read(
        id: MeasureId,
        view: &View<'_>,
        names: impl IntoIterator<Item = &'a str>,
    ) -> Result<Self, Reason> {
        let mut out = Self::default();
        for name in names {
            out.items.entry(history_item(id, name)).or_default();
        }
        let mut pending = out.items.len();
        if pending == 0 {
            return Ok(out);
        }
        let Some(history) = view
            .runs()
            .ok()
            .and_then(|runs| runs.past.as_ref().ok())
            .and_then(|past| past.values.as_ref().ok())
        else {
            return Ok(out);
        };
        for (index, run) in history.iter().rev().enumerate() {
            view.work().draw(1 + run.values.len() as u64)?;
            if run.kind != "value" || run.check != "scheduled" {
                continue;
            }
            for (row, item, data) in &run.values {
                if row != id.0 {
                    continue;
                }
                if row == "lighthouse-score" {
                    pending -= out.page(view, index, item, data)?;
                } else {
                    pending -= out.record(
                        index,
                        item,
                        data["number"].as_f64().filter(|_| data["bound"] == "exact"),
                    );
                }
            }
            if pending == 0 {
                break;
            }
        }
        Ok(out)
    }

    fn page(
        &mut self,
        view: &View<'_>,
        index: usize,
        item: &str,
        data: &serde_json::Value,
    ) -> Result<usize, Reason> {
        let Some(group) = data.as_object() else {
            return Ok(0);
        };
        view.work().draw(group.len() as u64)?;
        let mut finished = 0;
        for (metric, value) in group {
            finished += self.record(index, &format!("{item} / {metric}"), value.as_f64());
        }
        Ok(finished)
    }

    /// Return the number of series that became complete at this reading.
    fn record(&mut self, index: usize, key: &str, value: Option<f64>) -> usize {
        let Some(series) = self.items.get_mut(key) else {
            return 0;
        };
        let complete = series.finished();
        series.record(index, value);
        usize::from(!complete && series.finished())
    }

    fn recent(
        &self,
        id: MeasureId,
        name: &str,
        range: std::ops::RangeInclusive<f64>,
    ) -> Option<&[f64]> {
        let series = self.items.get(history_item(id, name).as_ref())?;
        (!series.invalid
            && series.values.len() == 20
            && series.values.iter().all(|n| range.contains(n)))
        .then_some(series.values.as_slice())
    }

    pub(super) fn with_spread(
        &self,
        id: MeasureId,
        name: &str,
        range: std::ops::RangeInclusive<f64>,
        now: f64,
    ) -> String {
        let Some(prior) = self.recent(id, name, range) else {
            return String::new();
        };
        let mean = prior.iter().sum::<f64>() / 20.0;
        let variance = prior.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / 20.0;
        format!(
            " Mean of 20 earlier values {mean:.4}, change {:+.4}, standard deviation {:.4}.",
            now - mean,
            variance.sqrt()
        )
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
    let history = History::read(id, view, [name])?;
    let Some(prior) = history.recent(id, name, range) else {
        return Ok(String::new());
    };
    let mean = prior.iter().sum::<f64>() / 20.0;
    if !mean.is_finite() || !(now - mean).is_finite() {
        return Ok(String::new());
    }
    Ok(format!(
        " Mean of 20 earlier values {mean:.4}, change {:+.4}.",
        now - mean
    ))
}
