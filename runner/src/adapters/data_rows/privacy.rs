//! Trusted aggregates for synthetic exports. Never read a class or category value.
use super::{BTreeSet, Deserialize, EvidenceFact, Reason, records};
use crate::engine::answer::Amount;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Export {
    revision: String,
    complete: bool,
    dataset: String,
    keys: Vec<String>,
    category: String,
    minimum_k: u32,
    minimum_l: u32,
    maximum_t_nano: u32,
    groups: u32,
    rows: u32,
    k: u32,
    l: u32,
    t: [u64; 2],
}

impl Export {
    fn scores(&self, head: &Self) -> Result<[f64; 3], Reason> {
        let keys = self.keys.iter().collect::<BTreeSet<_>>();
        if self.keys.len() != keys.len()
            || !(1..=127).contains(&keys.len())
            || !keys.iter().all(|s| records::label(s))
            || keys.contains(&self.category)
            || !records::label(&self.dataset)
            || !records::label(&self.category)
            || self.dataset != head.dataset
            || self.category != head.category
            || keys != head.keys.iter().collect()
            || self.minimum_k != head.minimum_k
            || self.minimum_l != head.minimum_l
            || self.maximum_t_nano != head.maximum_t_nano
        {
            return Err(Reason::UnclearLink);
        }
        let [part, whole] = self.t;
        let n = u64::from(self.rows);
        if !self.complete
            || !(1..=1_000_000).contains(&self.rows)
            || !(1..=1_000_000).contains(&self.minimum_k)
            || !(1..=1_000_000).contains(&self.minimum_l)
            || self.maximum_t_nano > 1_000_000_000
            || !(1..=self.rows).contains(&self.groups)
            || !(1..=self.rows / self.groups).contains(&self.k)
            || !(1..=self.k).contains(&self.l)
            || (self.groups == 1 && self.k != self.rows)
            || whole == 0
            || whole > n * n
            || part > whole
            || part * n > whole * (n - u64::from(self.k))
        {
            return Err(Reason::UnknownForm);
        }
        let distance = Amount::Share { part, whole }
            .as_number()
            .ok_or(Reason::UnknownForm)?;
        Ok([f64::from(self.k), f64::from(self.l), distance])
    }
}

pub(super) fn read(
    text: &str,
    item: &str,
    tree: &str,
    bases: &[String],
) -> Result<Vec<EvidenceFact>, Reason> {
    let (head, old) = records::snapshots::<Export>(text, tree, bases, |s| &s.revision)?;
    let scores = head.scores(&head)?;
    let history = old
        .iter()
        .map(|s| s.scores(&head))
        .collect::<Result<Vec<_>, _>>()?;
    let [num, den] = head.t.map(u128::from);
    let limits = [
        ("k", f64::from(head.minimum_k), head.k < head.minimum_k),
        ("l", f64::from(head.minimum_l), head.l < head.minimum_l),
        (
            "t",
            f64::from(head.maximum_t_nano) / 1e9,
            num * 1_000_000_000 > den * u128::from(head.maximum_t_nano),
        ),
    ];
    let mut facts = Vec::new();
    for (i, (metric, limit, beyond)) in limits.into_iter().enumerate() {
        let prior = history.iter().map(|s| s[i]).collect::<Vec<_>>();
        let payload = (head.rows, head.groups, metric, limit, beyond, &prior);
        facts.push(EvidenceFact {
            row: "k-anonymity".into(),
            item: item.into(),
            unit: None,
            name: Some(format!("{} / {metric}", head.dataset)),
            value: scores[i],
            base: match prior.as_slice() {
                [one] => Some(*one),
                _ => None,
            },
            text: Some(serde_json::to_string(&payload).map_err(|_error| Reason::UnknownForm)?),
            line: None,
            path: None,
            tries: None,
        });
    }
    Ok(facts)
}
