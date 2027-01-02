//! Interval totals from one handler version or one phase of a cache.
use super::{
    BTreeMap, Deserialize, EvidenceFact, Metric, Observation, Reason, Snapshot, Stats, records,
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::adapters::operations) struct Cache {
    phase: String,
    hits: [u32; 3],
    misses: [u32; 3],
    reset: bool,
}

impl Observation for Cache {
    const ROW: &'static str = "cache-hit-ratio";
    fn summarize(&self, head: &Self, duration: u32) -> Result<Stats, Reason> {
        let [start, end, hits] = self.hits;
        let [from, to, misses] = self.misses;
        if self.reset
            || [start, end] != [0, duration]
            || [from, to] != [0, duration]
            || (hits == 0 && misses == 0)
        {
            return Err(Reason::ReportCut);
        }
        let phase = &self.phase;
        if !matches!(phase.as_str(), "cold" | "warm") || *phase != head.phase {
            return Err(Reason::UnclearLink);
        }
        Ok(Stats {
            counts: BTreeMap::from([("hits", hits), ("misses", misses)]),
            metrics: vec![Metric {
                label: format!("{phase} / {duration} ms"),
                value: Some(f64::from(hits) / (f64::from(hits) + f64::from(misses))),
                beyond: None,
                detail: format!(
                    "{hits} hits and {misses} misses during the {phase} phase. Compare only the same phase."
                ),
            }],
        })
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Letters {
    received: (String, u32),
    aside: (String, u32),
    reset: bool,
}

impl Letters {
    fn counts(&self) -> Result<(&str, u32, u32), Reason> {
        let (version, total) = &self.received;
        let (other, part) = &self.aside;
        if !records::label(version) || version != other {
            return Err(Reason::UnclearLink);
        }
        if self.reset || *total == 0 || part > total {
            return Err(Reason::ReportCut);
        }
        Ok((version, *part, *total))
    }
}

pub(in crate::adapters::operations) fn letters(
    text: &str,
    item: &str,
    tree: &str,
    bases: &[String],
) -> Result<Vec<EvidenceFact>, Reason> {
    let (head, prior) =
        records::snapshots::<Snapshot<Letters>>(text, tree, bases, |r| &r.revision)?;
    let series = std::iter::once(&head)
        .chain(&prior)
        .map(|w| {
            w.validate(&head)?;
            w.observation.counts()
        })
        .collect::<Result<Vec<_>, Reason>>()?;
    let rate = |(_, a, b): (&str, u32, u32)| f64::from(a) / f64::from(b);
    let payload =
        serde_json::to_string(&(head.window_ms, &series)).map_err(|_error| Reason::UnknownForm)?;
    Ok(vec![EvidenceFact {
        row: "dead-letter-share".into(),
        item: item.into(),
        unit: None,
        name: Some(format!("{} / set aside", head.service)),
        value: rate(series[0]),
        base: match series.as_slice() {
            [_, one] => Some(rate(*one)),
            _ => None,
        },
        text: Some(payload),
        line: None,
        path: None,
        tries: None,
    }])
}
