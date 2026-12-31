//! Compare destructive changes using the classification predating this change.
use super::{Answers, MeasureId, Place, Reason, gap};
use crate::adapters::Observation;
use crate::config::declared::Plan;
use crate::engine::answer::{BaseMatch, Finding};
use std::collections::{BTreeMap, BTreeSet};

pub(super) const ROW: MeasureId = MeasureId("destroyed-stateful-parts");

pub(super) fn valid(kinds: &[String]) -> bool {
    let mut seen = BTreeSet::new();
    kinds.iter().all(|line| {
        let Some(("stateful" | "stateless", kind)) = line.split_once('/') else {
            return false;
        };
        Plan::valid_kind(kind) && seen.insert(kind)
    })
}

pub(super) fn compare(
    out: &mut Answers<'_>,
    step: &str,
    rules: &[String],
    changes: &[String],
    old: &[Observation],
) {
    let policy: BTreeMap<_, _> = rules
        .iter()
        .filter_map(|line| line.split_once('/'))
        .map(|(class, kind)| (kind, class))
        .collect();
    let mut unknown = BTreeSet::new();
    for key in changes {
        let Some((action, subject)) = key.split_once(':') else {
            continue;
        };
        let Some((kind, _)) = subject.split_once(':') else {
            continue;
        };
        match policy.get(kind) {
            Some(&"stateless") => continue,
            Some(&"stateful") => {}
            _ => {
                unknown.insert(kind);
                continue;
            }
        }
        if action.starts_with("approved-") {
            continue;
        }
        let place = Place::project().named(&format!("{step}:{key}"));
        let mut finding = Finding::new(
            place,
            format!("plan would {action} a stateful resource without recorded approval"),
        );
        finding.at_base = old
            .iter()
            .map(|obs| {
                if obs.items().binary_search(key).is_ok() {
                    BaseMatch::There
                } else {
                    BaseMatch::NotThere
                }
            })
            .collect();
        out.finding(ROW, finding);
    }
    for kind in unknown {
        out.unresolved_item(ROW, gap(&format!("{step}:{kind}"), Reason::NothingDeclared));
    }
}
