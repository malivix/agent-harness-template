//! Report the intersection size without releasing any records or their fingerprints.
use super::{Deserialize, EvidenceFact, Reason, records};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Split {
    revision: String,
    complete: bool,
    dataset: String,
    schema: String,
    training: u32,
    testing: u32,
    shared: u32,
}

impl Split {
    fn check(&self, head: &Self) -> Result<(), Reason> {
        if !self.complete
            || !(1..=1_000_000).contains(&self.training)
            || !(1..=1_000_000).contains(&self.testing)
            || self.shared > self.training.min(self.testing)
        {
            return Err(Reason::ReportCut);
        }
        if !records::label(&self.dataset)
            || self.dataset != head.dataset
            || self.schema.len() != 64
            || !self.schema.bytes().all(|c| c.is_ascii_hexdigit())
            || self.schema != head.schema
        {
            return Err(Reason::UnclearLink);
        }
        Ok(())
    }
}

pub(super) fn read(
    text: &str,
    item: &str,
    tree: &str,
    bases: &[String],
) -> Result<Vec<EvidenceFact>, Reason> {
    let (head, old) = records::snapshots::<Split>(text, tree, bases, |s| &s.revision)?;
    head.check(&head)?;
    for base in &old {
        base.check(&head)?;
    }
    let prior = old.iter().map(|s| s.shared).collect::<Vec<_>>();
    let payload = ([head.training, head.testing, head.shared], &prior);
    Ok(vec![EvidenceFact {
        row: "test-data-leakage".into(),
        item: item.into(),
        unit: None,
        name: Some(head.dataset),
        value: f64::from(head.shared),
        base: match prior.as_slice() {
            [one] => Some(f64::from(*one)),
            _ => None,
        },
        text: Some(serde_json::to_string(&payload).map_err(|_error| Reason::UnknownForm)?),
        line: None,
        path: None,
        tries: None,
    }])
}
