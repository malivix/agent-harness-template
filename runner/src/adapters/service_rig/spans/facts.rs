//! Keep raw time windows out of the profile.
use super::{Analysis, EvidenceFact, Reason, TraceObservation as Observation};

impl Observation {
    fn base(&self) -> Option<f64> {
        match self {
            Self::Tail { prior, .. } if prior.len() == 1 => prior[0],
            Self::Parents { prior, .. } | Self::Edge { prior, .. } if prior.len() == 1 => {
                Some(f64::from(u8::from(prior[0])))
            }
            Self::Tail { .. }
            | Self::MissingParent
            | Self::Parents { .. }
            | Self::Edge { .. }
            | Self::Inventory => None,
        }
    }
}

impl Analysis {
    pub(super) fn facts(
        &self,
        row: &str,
        item: &str,
        history: &[Self],
    ) -> Result<Vec<EvidenceFact>, Reason> {
        let mut facts = Vec::new();
        let mut record =
            |name: String, value: f64, observation: Observation| -> Result<(), Reason> {
                facts.push(EvidenceFact {
                    row: row.into(),
                    item: item.into(),
                    path: None,
                    line: None,
                    name: Some(name),
                    value,
                    base: observation.base(),
                    unit: None,
                    tries: None,
                    text: Some(
                        serde_json::to_string(&observation)
                            .map_err(|_error| Reason::UnknownForm)?,
                    ),
                });
                Ok(())
            };
        if row == "fan-out-tail" {
            if self.callers.is_empty() {
                return Err(Reason::NoSamples);
            }
            for (name, calls) in &self.callers {
                let Some(width) = calls.width() else {
                    record(name.clone(), 0.0, Observation::MissingParent)?;
                    continue;
                };
                let prior = history
                    .iter()
                    .map(|old| {
                        let before = old.callers.get(name)?;
                        Some(before.chance(before.width()?))
                    })
                    .collect();
                record(
                    name.clone(),
                    calls.chance(width),
                    Observation::Tail {
                        width,
                        slow: calls.slow,
                        total: calls.total,
                        prior,
                    },
                )?;
            }
        } else {
            if self.links.is_empty() {
                record("inventory".into(), 0.0, Observation::Inventory)?;
            }
            for (edge, link) in &self.links {
                let (from, to) = edge;
                let earlier = history.iter().map(|old| old.links.get(edge));
                let observation = if row == "broken-traces" {
                    Observation::Parents {
                        missing: link.missing,
                        total: link.total,
                        prior: earlier
                            .map(|other| other.is_some_and(|x| x.missing > 0))
                            .collect(),
                    }
                } else {
                    Observation::Edge {
                        from: from.clone(),
                        to: to.clone(),
                        in_code: link.in_code,
                        traced: link.total > 0,
                        prior: earlier.map(|x| x.is_some()).collect(),
                    }
                };
                record(format!("{from} to {to}"), 1.0, observation)?;
            }
        }
        Ok(facts)
    }
}
