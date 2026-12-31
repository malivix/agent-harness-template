//! Check returned identities and dates before comparing either side of the change.
use super::{LAG, Reason};
use crate::adapters::{Evidence, EvidenceFact, release_day};
use std::collections::{HashMap, HashSet};

pub(super) struct Reading<'a> {
    pub(super) value: f64,
    observed: &'a str,
    used: &'a str,
    target: &'a str,
}

impl<'a> Reading<'a> {
    fn parse(fact: &'a EvidenceFact) -> Result<Self, Reason> {
        let bad = Reason::UnknownForm;
        let mut fields = fact.text.as_deref().ok_or(bad)?.split(' ');
        let observed = fields.next().ok_or(bad)?;
        let used = fields.next().ok_or(bad)?;
        let target = fields.next().ok_or(bad)?;
        let now = release_day(observed)?;
        let start = release_day(used)?;
        let end = release_day(target)?;
        let value = f64::from(i32::try_from(end - start).map_err(|_range| bad)?);
        if fields.next().is_some()
            || now < start
            || now < end
            || fact.unit.as_deref() != Some("days")
            || fact.value.to_bits() != value.to_bits()
            || fact.base.is_some()
            || fact.tries.is_some()
            || fact.path.is_some()
            || fact.line.is_some()
        {
            return Err(bad);
        }
        Ok(Self {
            value,
            observed,
            used,
            target,
        })
    }
    pub(super) fn description(&self) -> String {
        let unit = if self.value.abs().to_bits() == 1.0_f64.to_bits() {
            "day"
        } else {
            "days"
        };
        format!(
            "{} {unit} from {} to the latest stable publication {} in the list dated {}",
            self.value, self.used, self.target, self.observed
        )
    }
}

pub(super) struct Readings<'a>(HashMap<&'a str, Result<Reading<'a>, Reason>>);

impl<'a> Readings<'a> {
    pub(super) fn from(answer: &'a Evidence, items: &[String]) -> Result<Self, Reason> {
        let wanted: HashSet<_> = items.iter().map(String::as_str).collect();
        let done = answer.done.get(LAG.0).map_or(&[][..], Vec::as_slice);
        let probe = answer.tree.is_empty() && answer.request.is_empty() && done.len() == 1;
        let mut pending: HashSet<_> = done.iter().map(String::as_str).collect();
        let bad = Reason::UnknownForm;
        if pending.len() != done.len()
            || !answer.complete
            || answer
                .more_items
                .get(LAG.0)
                .is_some_and(|more| !more.is_empty())
        {
            return Err(bad);
        }
        let stamp = crate::clock::utc_time(crate::clock::now());
        let mut observed = None;
        let mut targets = HashMap::new();
        let mut result = HashMap::new();
        for left in answer.left_out_of(LAG.0) {
            if left.item == crate::adapters::LeftOut::WHOLE_ROW {
                return Err(left.reason());
            }
            if !wanted.contains(left.item.as_str())
                || result
                    .insert(left.item.as_str(), Err(left.reason()))
                    .is_some()
            {
                return Err(bad);
            }
        }
        for fact in answer.facts_of(LAG.0) {
            let name = fact.name.as_deref().ok_or(bad)?;
            let valid = if probe {
                fact.item == done[0]
            } else {
                fact.item == name && pending.remove(name)
            };
            if !valid || !wanted.contains(name) {
                return Err(bad);
            }
            let record = Reading::parse(fact)?;
            if !answer.tree.is_empty() && record.observed != &stamp[..10] {
                return Err(Reason::ListTooOld);
            }
            let (package, _) = name.rsplit_once('@').ok_or(bad)?;
            if observed
                .replace(record.observed)
                .is_some_and(|old| old != record.observed)
                || targets
                    .insert(package, record.target)
                    .is_some_and(|old| old != record.target)
                || result.insert(name, Ok(record)).is_some()
            {
                return Err(bad);
            }
        }
        if (!probe && !pending.is_empty()) || result.len() != wanted.len() {
            return Err(Reason::ItemLeftOut);
        }
        Ok(Self(result))
    }

    pub(super) fn get(&self, key: &str) -> Result<&Reading<'a>, Reason> {
        self.0
            .get(key)
            .ok_or(Reason::ItemLeftOut)?
            .as_ref()
            .map_err(|r| *r)
    }
}
