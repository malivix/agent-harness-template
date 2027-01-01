//! Keep the actual input sizes and units beside the two measurements.
use super::{EvidenceFact, Reason, records};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Report {
    format: u32,
    name: String,
    path: String,
    line: u32,
    language: String,
    size: u32,
    head: Run,
    bases: Vec<Run>,
}

#[derive(Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Conditions {
    tool: String,
    settings: String,
    workload: String,
    counter: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Run {
    revision: String,
    conditions: Conditions,
    warm: bool,
    complete: bool,
    trials: Vec<Trial>,
}

/// Trial number followed by input size and observed operations.
type Trial = (u32, Vec<(u32, u32)>);

impl Run {
    fn check(&self, revision: &str, size: u32, width: usize) -> Result<(), Reason> {
        if self.revision != revision || revision.is_empty() {
            return Err(Reason::OtherTree);
        }
        if !self.warm || !self.complete || self.trials.len() != 3 {
            return Err(Reason::ReportCut);
        }
        for (i, (number, values)) in self.trials.iter().enumerate() {
            if *number as usize != i + 1 || values.len() != width {
                return Err(Reason::ReportCut);
            }
            for ((n, count), factor) in values.iter().zip([1, 2, 4]) {
                if Some(*n) != size.checked_mul(factor) || *count == 0 {
                    return Err(Reason::Undefined);
                }
            }
        }
        Ok(())
    }

    fn range(&self) -> [u32; 3] {
        let mut counts = std::array::from_fn(|i| self.trials[i].1[0].1);
        counts.sort_unstable();
        counts
    }

    fn slope(&self) -> Result<f64, Reason> {
        let sizes = &self.trials[0].1;
        if self.trials.iter().any(|(_, v)| v != sizes) {
            return Err(Reason::VariableWork);
        }
        Ok((f64::from(sizes[2].1) / f64::from(sizes[1].1)).log2())
    }
}

impl Report {
    fn pair(&self) -> Result<(&Run, &str), Reason> {
        let [old] = self.bases.as_slice() else {
            return Err(Reason::NoBaseReport);
        };
        let spec = &self.head.conditions;
        if self.format != 1
            || self.line == 0
            || self.size == 0
            || !records::source(&self.path, &self.name, &self.language)
            || *spec != old.conditions
            || ![&spec.workload, &spec.tool, &spec.settings]
                .iter()
                .all(|id| records::label(id))
            || !matches!(
                spec.counter.as_str(),
                "calls" | "statements" | "allocations"
            )
        {
            return Err(Reason::UnknownForm);
        }
        Ok((old, &spec.counter))
    }
}

pub(super) fn read(
    row: &str,
    text: &str,
    item: &str,
    tree: &str,
    bases: &[String],
) -> Result<Vec<EvidenceFact>, Reason> {
    let data: Report = serde_json::from_str(text).map_err(|_error| Reason::UnknownForm)?;
    let [base] = bases else {
        return Err(Reason::NoBaseReport);
    };
    let (old, counter) = data.pair()?;
    let size = data.size;
    let width = if row == "growth-exponent" { 3 } else { 1 };
    data.head.check(tree, size, width)?;
    old.check(base, size, width)?;
    let (value, before, unit, note) = if width == 3 {
        let now = data.head.slope()?;
        let prior = old.slope()?;
        (
            now,
            prior,
            "slope",
            format!(
                "At sizes {size}, {} and {} the growth exponent for {counter} changed by {:+.6}",
                size * 2,
                size * 4,
                now - prior
            ),
        )
    } else {
        let [low, median, high] = data.head.range();
        let [start, previous, end] = old.range();
        let overlap = median > previous && low <= end;
        let ratio = f64::from(median) / f64::from(previous);
        let reason = if overlap {
            ". The ranges overlap, so the increase is uncertain"
        } else {
            ""
        };
        let note = format!(
            "At size {size} the median changed from {previous} to {median} {counter} ({ratio:.6} times). Ranges were {start} to {end} and {low} to {high}{reason}"
        );
        (
            f64::from(median),
            f64::from(previous),
            if overlap { "overlap" } else { "count" },
            note,
        )
    };
    Ok(vec![EvidenceFact {
        row: row.into(),
        item: item.into(),
        path: Some(data.path),
        line: Some(data.line),
        name: Some(data.name),
        value,
        base: Some(before),
        unit: Some(unit.into()),
        tries: None,
        text: Some(note),
    }])
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn growth_needs_all_three_sizes_and_equal_repetitions() {
        let mut run:Run=serde_json::from_str(r#"{"revision":"tip","conditions":{"tool":"test","settings":"fixed","workload":"batch","counter":"calls"},
        "warm":true,"complete":true,"trials":[[1,[[1,1],[2,4],[4,16]]],[2,[[1,1],[2,4],[4,16]]],[3,[[1,1],[2,4],[4,16]]]]}"#).unwrap();
        assert_eq!(run.check("tip", 1, 3), Ok(()));
        assert_eq!(run.slope(), Ok(2.0));
        run.trials[1].1[1].1 = 5;
        assert_eq!(run.slope(), Err(Reason::VariableWork));
        run.trials[1].1[1].0 = 3;
        assert_eq!(run.check("tip", 1, 3), Err(Reason::Undefined));
        run.trials[0].1.pop();
        assert_eq!(run.check("tip", 1, 3), Err(Reason::ReportCut));
    }
}
