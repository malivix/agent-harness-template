//! Compare each numeric feature with the same fixed reference on every revision.
use super::{BTreeMap, Deserialize, EvidenceFact, Reason, records};

mod stability;
use stability::Bins;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Export {
    revision: String,
    complete: bool,
    dataset: String,
    reference: String,
    n: u32,
    m: u32,
    count: usize,
    features: Vec<Feature>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Feature {
    name: String,
    unit: String,
    signature: String,
    ks: f64,
    w1: f64,
    bins: Option<Bins>,
}

fn digest(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

impl Export {
    fn index(&self, head: &Self) -> Result<BTreeMap<&str, &Feature>, Reason> {
        if !self.complete
            || self.features.len() != self.count
            || self.count == 0
            || self.n.min(self.m) == 0
        {
            return Err(Reason::ReportCut);
        }
        if self.count > 128 || self.n.max(self.m) > 1_000_000 {
            return Err(Reason::TooLarge);
        }
        if !records::label(&self.dataset)
            || !records::label(&self.reference)
            || self.dataset != head.dataset
            || self.reference != head.reference
            || self.n != head.n
            || self.count != head.count
        {
            return Err(Reason::UnclearLink);
        }
        let mut map = BTreeMap::new();
        for f in &self.features {
            if !records::label(&f.name)
                || !records::label(&f.unit)
                || !digest(&f.signature)
                || map.insert(f.name.as_str(), f).is_some()
            {
                return Err(Reason::UnclearLink);
            }
            if !(0.0..=1.0).contains(&f.ks)
                || !(0.0..=9_223_372_037.0).contains(&f.w1)
                || (f.ks == 0.0) != (f.w1 == 0.0)
            {
                return Err(Reason::UnknownForm);
            }
        }
        Ok(map)
    }
}

type Simulation = (usize, u32, u32, u32, f64);
struct Reading {
    name: String,
    unit: String,
    values: Vec<f64>,
    simulation: Option<Simulation>,
}

impl Reading {
    fn fact(self, row: &str, item: &str, head: &Export) -> Result<EvidenceFact, Reason> {
        let (&value, previous) = self.values.split_first().ok_or(Reason::ReportCut)?;
        let payload = (head.n, head.m, previous, self.simulation);
        Ok(EvidenceFact {
            row: row.into(),
            item: item.into(),
            value,
            base: match previous {
                [base] => Some(*base),
                _ => None,
            },
            text: Some(serde_json::to_string(&payload).map_err(|_error| Reason::UnknownForm)?),
            unit: Some(self.unit),
            name: Some(self.name),
            path: None,
            line: None,
            tries: None,
        })
    }
}

pub(super) fn read(
    row: &str,
    text: &str,
    item: &str,
    tree: &str,
    bases: &[String],
) -> Result<Vec<EvidenceFact>, Reason> {
    let (head, old) = records::snapshots::<Export>(text, tree, bases, |s| &s.revision)?;
    let tables = std::iter::once(&head)
        .chain(&old)
        .map(|s| Ok((s.m, s.index(&head)?)))
        .collect::<Result<Vec<_>, Reason>>()?;
    let mut facts = Vec::new();
    for (&name, &feature) in &tables[0].1 {
        let series = tables
            .iter()
            .map(|(m, table)| {
                let other = *table.get(name).ok_or(Reason::NoBaseReport)?;
                if other.unit != feature.unit || other.signature != feature.signature {
                    return Err(Reason::UnclearLink);
                }
                Ok((*m, other))
            })
            .collect::<Result<Vec<_>, Reason>>()?;
        let label = format!(
            "{} / {name} / {} / {}",
            head.dataset, head.reference, feature.unit
        );
        if row == "population-stability-index" {
            if let Some(bins) = &feature.bins {
                facts.push(
                    bins.reading(label, head.n, &series)?
                        .fact(row, item, &head)?,
                );
            } else if series.iter().any(|(_, f)| f.bins.is_some()) {
                return Err(Reason::UnclearLink);
            }
        } else {
            for (metric, unit) in [("KS", "share"), ("W1", feature.unit.as_str())] {
                let values = series
                    .iter()
                    .map(|(_, f)| if metric == "KS" { f.ks } else { f.w1 })
                    .collect();
                facts.push(
                    Reading {
                        name: format!("{label} / {metric}"),
                        unit: unit.into(),
                        values,
                        simulation: None,
                    }
                    .fact(row, item, &head)?,
                );
            }
        }
    }
    if facts.is_empty() {
        return Err(Reason::NothingDeclared);
    }
    Ok(facts)
}
