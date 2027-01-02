//! A missing observation never contributes a zero to the spread.
use super::{BTreeMap, Deserialize, EvidenceFact, Reason, records};
use crate::engine::answer::Amount;

type Counts = Option<[u64; 2]>;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Group {
    name: String,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    counts: Counts,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Export {
    revision: String,
    complete: bool,
    dataset: String,
    metric: String,
    partition: String,
    outcome: String,
    minimum: u64,
    count: usize,
    groups: Vec<Group>,
}

impl Export {
    fn names(&self) -> [&str; 4] {
        [&self.dataset, &self.metric, &self.partition, &self.outcome]
    }
    fn observations(&self, head: &Self) -> Result<BTreeMap<&str, Counts>, Reason> {
        if !self.complete
            || !(2..=128).contains(&self.count)
            || self.count != self.groups.len()
            || !(1..=1_000_000).contains(&self.minimum)
        {
            return Err(Reason::ReportCut);
        }
        if self.names() != head.names()
            || self.partition == self.outcome
            || !self.names().iter().all(|s| records::label(s))
            || self.minimum != head.minimum
            || self.count != head.count
        {
            return Err(Reason::UnclearLink);
        }
        let mut values = BTreeMap::new();
        let mut total = 0;
        for group in &self.groups {
            if !records::label(&group.name)
                || values.insert(group.name.as_str(), group.counts).is_some()
            {
                return Err(Reason::UnclearLink);
            }
            if let Some([hits, n]) = group.counts {
                if hits > n || !(self.minimum..=1_000_000 - total).contains(&n) {
                    return Err(Reason::UnknownForm);
                }
                total += n;
            }
        }
        values.insert("largest gap", gap(&values));
        Ok(values)
    }
}

// Compute the spread before rounding either proportion. Counts are at most a million.
fn gap(groups: &BTreeMap<&str, Counts>) -> Counts {
    let mut low = [1, 1];
    let mut high = [0, 1];
    for pair in groups.values() {
        let [n, d] = (*pair)?;
        if n * low[1] < low[0] * d {
            low = [n, d];
        }
        if n * high[1] > high[0] * d {
            high = [n, d];
        }
    }
    Some([high[0] * low[1] - low[0] * high[1], low[1] * high[1]])
}

pub(super) fn read(
    text: &str,
    item: &str,
    tree: &str,
    bases: &[String],
) -> Result<Vec<EvidenceFact>, Reason> {
    let (head, old) = records::snapshots::<Export>(text, tree, bases, |s| &s.revision)?;
    let current = head.observations(&head)?;
    let history = old
        .iter()
        .map(|s| s.observations(&head))
        .collect::<Result<Vec<_>, _>>()?;
    let mut facts = Vec::new();
    for (name, now) in current {
        let spread = name == "largest gap";
        if spread && now.is_none() {
            continue;
        }
        let mut counts = vec![now];
        for before in &history {
            counts.push(*before.get(name).ok_or(Reason::UnclearLink)?);
        }
        let number = |[part, whole]: [u64; 2]| Amount::Share { part, whole }.as_number();
        facts.push(EvidenceFact {
            row: "worst-slice-gap".into(),
            item: item.into(),
            unit: Some(if spread { "gap" } else { "rate" }.into()),
            name: Some(format!("{} / {} / {name}", head.dataset, head.metric)),
            value: now.and_then(number).unwrap_or_default(),
            base: match counts.as_slice() {
                [_, one] => one.and_then(number),
                _ => None,
            },
            text: Some(serde_json::to_string(&counts).map_err(|_error| Reason::UnknownForm)?),
            line: None,
            path: None,
            tries: None,
        });
    }
    Ok(facts)
}
