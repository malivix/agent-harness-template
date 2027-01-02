//! Join per-feature summaries only when the declarations agree across revisions.
use super::{BTreeMap, Deserialize, EvidenceFact, Reason, records};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Export {
    revision: String,
    complete: bool,
    dataset: String,
    key: String,
    served: u32,
    recomputed: u32,
    paired: u32,
    count: usize,
    features: Vec<Feature>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Feature {
    name: String,
    unit: String,
    definition: String,
    tolerance_nano: u64,
    different: u32,
}

impl Export {
    fn counts(&self, feature: &Feature) -> [u32; 4] {
        [
            feature.different,
            self.paired,
            self.served - self.paired,
            self.recomputed - self.paired,
        ]
    }

    fn index(&self, head: &Self) -> Result<BTreeMap<&str, &Feature>, Reason> {
        if !self.complete
            || self.features.len() != self.count
            || self.count == 0
            || self.paired > self.served.min(self.recomputed)
        {
            return Err(Reason::ReportCut);
        }
        if self.count > 127 || self.served.max(self.recomputed) > 1_000_000 {
            return Err(Reason::TooLarge);
        }
        if !records::label(&self.dataset)
            || !records::label(&self.key)
            || self.dataset != head.dataset
            || self.key != head.key
            || self.count != head.count
        {
            return Err(Reason::UnclearLink);
        }
        let mut map = BTreeMap::new();
        for f in &self.features {
            if f.different > self.paired
                || f.tolerance_nano >= 1 << 62
                || ![&f.name, &f.unit, &f.definition]
                    .iter()
                    .all(|s| records::label(s))
            {
                return Err(Reason::UnknownForm);
            }
            if self.key == f.name || map.insert(f.name.as_str(), f).is_some() {
                return Err(Reason::UnclearLink);
            }
        }
        Ok(map)
    }
}

pub(super) fn read(
    text: &str,
    item: &str,
    tree: &str,
    bases: &[String],
) -> Result<Vec<EvidenceFact>, Reason> {
    let (head, old) = records::snapshots::<Export>(text, tree, bases, |s| &s.revision)?;
    let history = old
        .iter()
        .map(|run| Ok((run, run.index(&head)?)))
        .collect::<Result<Vec<_>, Reason>>()?;
    let mut facts = Vec::new();
    for (name, current) in head.index(&head)? {
        let mut counts = vec![head.counts(current)];
        for (run, entries) in &history {
            let previous = entries.get(name).ok_or(Reason::NoBaseReport)?;
            if current.definition != previous.definition
                || current.unit != previous.unit
                || current.tolerance_nano != previous.tolerance_nano
            {
                return Err(Reason::UnclearLink);
            }
            counts.push(run.counts(previous));
        }
        let fraction = |n: u32, d: u32| f64::from(n) / f64::from(d);
        facts.push(EvidenceFact {
            row: "training-serving-skew".into(),
            item: item.into(),
            name: Some(format!("{} / {name}", head.dataset)),
            value: fraction(current.different, head.paired.max(1)),
            base: match counts.as_slice() {
                [_, [n, d, 0, 0]] if *d > 0 => Some(fraction(*n, *d)),
                _ => None,
            },
            unit: None,
            path: None,
            line: None,
            tries: None,
            text: Some(serde_json::to_string(&counts).map_err(|_error| Reason::UnknownForm)?),
        });
    }
    Ok(facts)
}
