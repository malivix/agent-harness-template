//! Two complete readings of the same callback. Buckets include both ends.
use super::{EvidenceFact, Reason, records};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Report {
    format: u32,
    revision: String,
    language: String,
    path: String,
    line: u32,
    name: String,
    scope: String,
    unit: String,
    limit: u64,
    runs: [Run; 2],
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Run {
    id: String,
    complete: bool,
    steps: u32,
    buckets: Vec<(u64, u64, u32)>,
}
impl Run {
    fn count(&self, limit: u64, scale: u64) -> Result<u32, Reason> {
        if !self.complete || self.steps == 0 {
            return Err(Reason::ReportCut);
        }
        let mut last = None;
        let mut total = 0u32;
        let mut over = 0u32;
        for &(low, high, n) in &self.buckets {
            if low > high || last.is_some_and(|end| end >= low) {
                return Err(Reason::UnknownForm);
            }
            last = Some(high);
            high.checked_mul(scale).ok_or(Reason::TooLarge)?;
            total = total.checked_add(n).ok_or(Reason::TooLarge)?;
            if low > limit {
                over += n;
            } else if high > limit && n != 0 {
                return Err(Reason::SplitBucket);
            }
        }
        if self.steps != total {
            return Err(Reason::ReportCut);
        }
        Ok(over)
    }
}

pub(super) fn read(text: &str, item: &str, tree: &str) -> Result<Vec<EvidenceFact>, Reason> {
    let data: Report = serde_json::from_str(text).map_err(|_error| Reason::UnknownForm)?;
    if tree.is_empty() || data.revision != tree {
        return Err(Reason::OtherTree);
    }
    let [first, second] = &data.runs;
    if data.format != 1
        || data.scope != "callback"
        || data.limit == 0
        || data.line == 0
        || data.language == "go"
        || !super::source(&data.path, &data.name, &data.language)
        || !records::label(&first.id)
        || !records::label(&second.id)
        || first.id == second.id
        || first.steps != second.steps
    {
        return Err(Reason::UnknownForm);
    }
    let scale = match data.unit.as_str() {
        "ns" => 1,
        "us" => 1000,
        "ms" => 1_000_000,
        _ => return Err(Reason::UnknownForm),
    };
    let limit = data
        .limit
        .checked_mul(scale)
        .filter(|n| *n < 9_000_000_000_000_000)
        .ok_or(Reason::TooLarge)?;
    let count = |run: &Run| run.count(data.limit, scale).map(f64::from);
    let facts = [
        ("first", count(first)?),
        ("second", count(second)?),
        ("steps", f64::from(first.steps)),
        (
            "limit_ns",
            limit
                .to_string()
                .parse::<f64>()
                .map_err(|_error| Reason::TooLarge)?,
        ),
    ];
    Ok(facts
        .into_iter()
        .map(|(unit, value)| EvidenceFact {
            row: "event-loop-slow-steps".into(),
            item: item.into(),
            path: Some(data.path.clone()),
            line: Some(data.line),
            name: Some(data.name.clone()),
            value,
            base: None,
            unit: Some(unit.into()),
            tries: None,
            text: None,
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_edges_empty_buckets_and_lost_steps() {
        let mut run = Run {
            id: "one".into(),
            complete: true,
            steps: 5,
            buckets: vec![(0, 10, 2), (11, 12, 3)],
        };
        assert_eq!(run.count(10, 1000), Ok(3));
        assert_eq!(run.count(11, 1000), Err(Reason::SplitBucket));
        run.buckets[1] = (10, 11, 3);
        assert_eq!(run.count(10, 1), Err(Reason::UnknownForm));
        run.buckets[1] = (11, 12, 0);
        assert_eq!(run.count(11, 1), Err(Reason::ReportCut));
        run.steps = 2;
        assert_eq!(run.count(11, 1), Ok(0));
        run.buckets.push((13, u64::MAX, 0));
        assert_eq!(run.count(11, 1000), Err(Reason::TooLarge));
    }
}
