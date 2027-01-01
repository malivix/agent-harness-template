//! Read native PostgreSQL JSON without passing plan expressions to the profile.
use super::{EvidenceFact, Reason, Report, records};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[cfg(test)]
mod tests;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Snapshot {
    revision: String,
    complete: bool,
    conditions: String,
    seed: u32,
    count: usize,
    entries: Vec<Entry>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    name: String,
    path: String,
    line: u32,
    background: bool,
    aggregate: bool,
    production_size: Option<u64>,
    #[serde(default)]
    prior_errors: Vec<Vec<f64>>,
    samples: Vec<Sample>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Sample {
    size: u64,
    analyzed: bool,
    warm: bool,
    runs: [Execution; 2],
}

// The embedded EXPLAIN objects contain many other fields. Never render them.
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Execution {
    plan: Node,
    #[serde(rename = "Execution Time")]
    ms: f64,
    #[serde(rename = "Planning Time")]
    planning: f64,
}

#[derive(Deserialize)]
struct Node {
    #[serde(rename = "Node Type")]
    kind: String,
    #[serde(rename = "Plan Rows")]
    estimate: f64,
    #[serde(rename = "Actual Rows")]
    rows: f64,
    #[serde(rename = "Actual Loops")]
    loops: u64,
    #[serde(rename = "Shared Hit Blocks")]
    hits: Option<u32>,
    #[serde(rename = "Shared Read Blocks")]
    reads: Option<u32>,
    #[serde(default, rename = "Plans")]
    children: Vec<Node>,
}

impl Node {
    fn check(&self) -> Result<(), Reason> {
        if self.kind.is_empty() || self.estimate < 0.0 || self.rows < 0.0 {
            return Err(Reason::UnknownForm);
        }
        self.children.iter().try_for_each(Self::check)
    }

    fn estimates(&self, out: &mut Vec<(f64, f64, u64)>) {
        if self.loops == 0 {
            return;
        }
        if self.rows >= 1.0 {
            out.push((self.estimate, self.rows, self.loops));
        }
        for child in &self.children {
            child.estimates(out);
        }
    }

    fn blocks(&self) -> Result<[u64; 3], Reason> {
        if self.rows.fract() != 0.0 || self.rows > 9_007_199_254_740_991.0 {
            return Err(Reason::UnknownForm);
        }
        Ok([
            u64::from(self.hits.ok_or(Reason::ReportCut)?),
            u64::from(self.reads.ok_or(Reason::ReportCut)?),
            format!("{:.0}", self.rows)
                .parse()
                .map_err(|_error| Reason::UnknownForm)?,
        ])
    }
}

type Observations = [[u64; 3]; 2];

#[derive(Deserialize, Serialize)]
pub(crate) struct PageGrowth {
    pub(crate) sizes: [u64; 2],
    pub(crate) observations: Observations,
    pub(crate) previous: Vec<f64>,
    pub(crate) aggregate: bool,
}

// Subtract before rounding. Equal fractions need the same representation
// even when the initial page counts or numbers of returned rows differ.
fn delta(blocks: Observations) -> Result<f64, Reason> {
    let [(small, x), (large, y)] = blocks.map(|[hits, reads, rows]| {
        (
            i128::from(hits) + i128::from(reads),
            i128::from(rows.max(1)),
        )
    });
    // At most 33 bits for the sum of two counters and 53 for each row count.
    let numerator = large * x - small * y;
    let denominator = x * y;
    let (mut divisor, mut remainder) = (numerator.abs(), denominator);
    while remainder != 0 {
        (divisor, remainder) = (remainder, divisor % remainder);
    }
    let rounded = |n: i128| {
        (n / divisor)
            .to_string()
            .parse::<f64>()
            .map_err(|_error| Reason::Undefined)
    };
    Ok(rounded(numerator)? / rounded(denominator)?)
}

impl Sample {
    fn check(&self, last: u64) -> Result<(), Reason> {
        if !self.analyzed || !self.warm || self.size <= last {
            return Err(Reason::Undefined);
        }
        for run in &self.runs {
            if run.ms < 0.0
                || run.planning < 0.0
                || run.plan.loops != 1
                || run.plan.rows.fract() != 0.0
            {
                return Err(Reason::UnknownForm);
            }
            run.plan.check()?;
        }
        let [first, second] = &self.runs;
        if first.plan.rows.total_cmp(&second.plan.rows).is_ne()
            || first.plan.kind != second.plan.kind
        {
            return Err(Reason::UnclearLink);
        }
        Ok(())
    }
}

impl Snapshot {
    fn entries(&self) -> Result<BTreeMap<&str, &Entry>, Reason> {
        if !self.complete || self.entries.len() != self.count || !records::label(&self.conditions) {
            return Err(Reason::ReportCut);
        }
        let mut map = BTreeMap::new();
        for entry in &self.entries {
            if entry.line == 0
                || entry.path.len() > 4096
                || !records::valid_target(&entry.name, &entry.path)
                || map.insert(entry.name.as_str(), entry).is_some()
            {
                return Err(Reason::UnclearLink);
            }
            if !(1..=2).contains(&entry.samples.len()) {
                return Err(Reason::ReportCut);
            }
            let mut last = 0;
            for sample in &entry.samples {
                sample.check(last)?;
                last = sample.size;
            }
        }
        Ok(map)
    }
}

impl Entry {
    fn fact(&self, row: &str, item: &str) -> EvidenceFact {
        EvidenceFact {
            row: row.into(),
            item: item.into(),
            path: Some(self.path.clone()),
            line: Some(self.line),
            name: Some(self.name.clone()),
            unit: None,
            tries: None,
            value: 0.0,
            base: None,
            text: None,
        }
    }

    fn pair(&self) -> Result<([u64; 2], Observations), Reason> {
        let [first, last] = self.samples.as_slice() else {
            return Err(Reason::ReportCut);
        };
        let nodes = [&first.runs[1].plan, &last.runs[1].plan];
        if self.aggregate && !nodes.iter().all(|n| n.kind == "Aggregate") {
            return Err(Reason::UnclearLink);
        }
        Ok((
            [first.size, last.size],
            [nodes[0].blocks()?, nodes[1].blocks()?],
        ))
    }

    fn pages(
        &self,
        fact: &mut EvidenceFact,
        history: &[BTreeMap<&str, &Entry>],
    ) -> Result<(), Reason> {
        let (sizes, observations) = self.pair()?;
        let mut previous = Vec::new();
        for base in history {
            let old = base.get(self.name.as_str()).ok_or(Reason::NoBaseReport)?;
            let (before, counts) = old.pair()?;
            if before != sizes
                || old.aggregate != self.aggregate
                || old.background != self.background
            {
                return Err(Reason::UnclearLink);
            }
            previous.push(delta(counts)?);
        }
        fact.value = delta(observations)?;
        if let [only] = previous.as_slice() {
            fact.base = Some(*only);
        }
        let data = PageGrowth {
            sizes,
            observations,
            previous,
            aggregate: self.aggregate,
        };
        fact.text = Some(serde_json::to_string(&data).map_err(|_error| Reason::UnknownForm)?);
        Ok(())
    }

    fn measure(
        &self,
        row: &str,
        item: &str,
        history: &[BTreeMap<&str, &Entry>],
        conditions: &str,
    ) -> Result<Vec<EvidenceFact>, Reason> {
        let mut fact = self.fact(row, item);
        let sample = self.samples.last().ok_or(Reason::ReportCut)?;
        let run = &sample.runs[1];
        match row {
            "pages-per-row" => self.pages(&mut fact, history)?,
            "query-time" => {
                if self.production_size != Some(sample.size) {
                    return Err(Reason::Undefined);
                }
                fact.value = run.ms;
                fact.unit = Some(
                    if self.background {
                        "background"
                    } else {
                        "interactive"
                    }
                    .into(),
                );
                fact.text = Some(format!(
                    "Second execution at {} rows under {conditions}. Planning took {} ms separately.",
                    sample.size, run.planning
                ));
            }
            "planner-q-error" => {
                let mut counts = Vec::new();
                run.plan.estimates(&mut counts);
                if counts.is_empty() {
                    return Err(Reason::Undefined);
                }
                if !self.prior_errors.is_empty() && self.prior_errors.len() != counts.len() {
                    return Err(Reason::UnclearLink);
                }
                let mut result = Vec::new();
                for (i, (estimate, rows, loops)) in counts.into_iter().enumerate() {
                    if estimate < 1.0 {
                        return Err(Reason::Undefined);
                    }
                    let mut node = fact.clone();
                    node.name = Some(format!("{} node {}", self.name, i + 1));
                    node.value = (estimate / rows).max(rows / estimate);
                    let prior = self.prior_errors.get(i).map_or(&[][..], Vec::as_slice);
                    let trend = change(node.value, prior)?;
                    node.text = Some(format!(
                        "Estimated {estimate} rows and observed {rows} per loop over {loops} loops.{trend}"
                    ));
                    result.push(node);
                }
                return Ok(result);
            }
            _ => return Err(Reason::UnknownForm),
        }
        Ok(vec![fact])
    }
}

fn change(current: f64, prior: &[f64]) -> Result<String, Reason> {
    if prior.len() > 20 || prior.iter().any(|v| *v < 1.0) {
        return Err(Reason::UnknownForm);
    }
    if prior.len() < 20 {
        return Ok(String::new());
    }
    let mean = prior.iter().sum::<f64>() / 20.0;
    if !mean.is_finite() {
        return Err(Reason::Undefined);
    }
    Ok(format!(
        " Earlier mean {mean:.2}, change {:+.2}.",
        current - mean
    ))
}

pub(super) fn read(
    row: &str,
    text: &str,
    item: &str,
    tree: &str,
    bases: &[String],
) -> Result<Vec<EvidenceFact>, Reason> {
    let report: Report<Snapshot> =
        serde_json::from_str(text).map_err(|_error| Reason::UnknownForm)?;
    if report.producer != "postgresql" {
        return Err(Reason::UnknownForm);
    }
    let (head, previous) = if row == "pages-per-row" {
        super::ordered(report, tree, bases, |s| &s.revision)?
    } else {
        if !report.complete {
            return Err(Reason::ReportCut);
        }
        super::validate(
            report.format,
            &report.producer,
            &report.version,
            &report.head.revision,
            tree,
        )?;
        (report.head, Vec::new())
    };
    let mut history = Vec::new();
    for old in &previous {
        if old.conditions != head.conditions || old.seed != head.seed {
            return Err(Reason::UnclearLink);
        }
        history.push(old.entries()?);
    }
    let mut facts = Vec::new();
    for entry in head.entries()?.values() {
        match entry.measure(row, item, &history, &head.conditions) {
            Ok(measured) => facts.extend(measured),
            Err(why @ (Reason::NoBaseReport | Reason::Undefined)) => {
                let mut missing = entry.fact(row, item);
                missing.unit = Some("unresolved".into());
                missing.text = Some(why.text().into());
                facts.push(missing);
            }
            Err(other) => return Err(other),
        }
    }
    Ok(facts)
}
