//! Compare a trusted refresh with earlier observations of the same workspace.
use super::{Answers, MeasureId, Place, Reason, gap};
use crate::adapters::Observation;
use crate::config::declared::{BuildInput, Plan};
use crate::engine::answer::{BaseMatch, Finding};
use std::collections::{BTreeMap, BTreeSet};

pub(super) const ROW: MeasureId = MeasureId("infrastructure-drift");

pub(super) fn valid(fields: &[String]) -> bool {
    fields.iter().all(|s| {
        s.rsplit_once('/')
            .is_some_and(|(kind, name)| Plan::valid_kind(kind) && BuildInput::valid_step(name))
    })
}

type Ignore<'a> = BTreeMap<&'a str, BTreeSet<String>>;
type Changes<'a> = BTreeMap<&'a str, BTreeSet<&'a str>>;

// The reader has already checked the shape and uniqueness of each subject.
fn changes<'a>(obs: &'a Observation, ignore: &Ignore<'_>) -> Changes<'a> {
    let mut keys = Changes::new();
    for entry in obs.items() {
        if entry.starts_with("ticketed-") {
            continue;
        }
        let Some((action, subject)) = entry.split_once(':') else {
            continue;
        };
        if action != "changed" {
            keys.insert(entry, BTreeSet::new());
            continue;
        }
        let Some((kind, _)) = subject.split_once(':') else {
            continue;
        };
        let Some((item, fields)) = entry.rsplit_once(':') else {
            continue;
        };
        let exceptions = ignore.get(kind);
        let due: BTreeSet<_> = fields
            .split(',')
            .filter(|field| !exceptions.is_some_and(|set| set.contains(*field)))
            .collect();
        if !due.is_empty() {
            keys.insert(item, due);
        }
    }
    keys
}
fn listed(obs: &Observation) -> bool {
    matches!(obs, Observation::Drift { listed: true, .. })
}
// Different earlier revisions can account for different fields.
fn has_new_field(item: &str, fields: &BTreeSet<&str>, previous: &[(bool, Changes<'_>)]) -> bool {
    fields.iter().any(|field| {
        !previous.iter().any(|(_, keys)| {
            keys.get(item)
                .is_some_and(|earlier| earlier.contains(field))
        })
    })
}

pub(super) fn compare(
    out: &mut Answers<'_>,
    step: &str,
    rules: &[String],
    head: &Observation,
    old: &[Observation],
) {
    let mut ignore = Ignore::new();
    for rule in rules {
        if let Some((kind, field)) = rule.rsplit_once('/') {
            ignore
                .entry(kind)
                .or_default()
                .insert(crate::sha256::hex(field.as_bytes()));
        }
    }
    let previous: Vec<_> = old
        .iter()
        .map(|obs| (listed(obs), changes(obs, &ignore)))
        .collect();
    let inventory_gap = || gap(&format!("{step}:inventory"), Reason::PartUnread);
    if !listed(head) || old.iter().any(|o| !listed(o)) {
        out.unresolved_item(ROW, inventory_gap());
    }
    for (item, fields) in changes(head, &ignore) {
        let extra = item.starts_with("unmanaged:");
        let note = if extra {
            "inventory lists a resource outside the declared set"
        } else if item.starts_with("removed:") {
            "refresh no longer finds the recorded resource"
        } else {
            "refresh reports changes to recorded resource values"
        };
        let place = Place::project().named(&format!("{step}:{item}"));
        let mut finding = Finding::new(place, note.to_owned());
        let novel = has_new_field(item, &fields, &previous);
        finding.at_base = previous
            .iter()
            .map(|(covered, keys)| {
                if extra && !*covered {
                    BaseMatch::NotKnown(inventory_gap())
                } else if !novel
                    && keys
                        .get(item)
                        .is_some_and(|earlier| fields.is_empty() || !fields.is_disjoint(earlier))
                {
                    BaseMatch::There
                } else {
                    BaseMatch::NotThere
                }
            })
            .collect();
        out.finding(ROW, finding);
    }
}

#[cfg(test)]
mod tests {
    use super::{Changes, has_new_field};
    #[test]
    fn fields_from_two_earlier_revisions_are_still_old() {
        let first = Changes::from([("one", ["x"].into()), ("two", ["z"].into())]);
        let second = Changes::from([("one", ["y"].into())]);
        let bases = [(true, first), (true, second)];
        assert!(!has_new_field("one", &["x", "y"].into(), &bases));
        assert!(has_new_field("one", &["x", "y", "z"].into(), &bases));
    }
}
