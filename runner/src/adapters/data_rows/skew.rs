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
    let now = head.index(&head)?;
    let history = old
        .iter()
        .map(|run| Ok((run, run.index(&head)?)))
        .collect::<Result<Vec<_>, Reason>>()?;
    let mut facts = Vec::new();
    for (name, current) in now {
        let mut prior = Vec::new();
        for (run, entries) in &history {
            let previous = entries.get(name).ok_or(Reason::NoBaseReport)?;
            if current.definition != previous.definition
                || current.unit != previous.unit
                || current.tolerance_nano != previous.tolerance_nano
            {
                return Err(Reason::UnclearLink);
            }
            let full = run.paired > 0 && run.paired == run.served && run.paired == run.recomputed;
            prior.push(full.then_some([previous.different, run.paired]));
        }
        let payload = (
            current.different,
            head.paired,
            head.served - head.paired,
            head.recomputed - head.paired,
            &prior,
        );
        let fraction = |[n, d]: [u32; 2]| f64::from(n) / f64::from(d);
        facts.push(EvidenceFact {
            row: "training-serving-skew".into(),
            item: item.into(),
            name: Some(format!("{} / {name}", head.dataset)),
            value: fraction([current.different, head.paired.max(1)]),
            base: match prior.as_slice() {
                [value] => value.map(fraction),
                _ => None,
            },
            unit: None,
            path: None,
            line: None,
            tries: None,
            text: Some(serde_json::to_string(&payload).map_err(|_error| Reason::UnknownForm)?),
        });
    }
    Ok(facts)
}
