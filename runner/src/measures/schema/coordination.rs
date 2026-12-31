//! Compare a declared invariant to its own recorded writer guarantee.

use std::collections::HashMap;

use super::{Answers, Finding, Gap, MeasureId, Reason, SideSet, View};
use crate::config::declared::DataRule;
use crate::engine::answer::Place;
use crate::formats::declared_query;

pub(super) const ROW: MeasureId = MeasureId("coordination-need");

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let rules = &view.declared()?.rules;
    if rules.is_empty() {
        return Err(Reason::NothingDeclared);
    }
    view.work().draw(view.sources().files.len() as u64)?;
    for (id, file) in view.sources().numbered() {
        if file.side.has(SideSet::HEAD)
            && file.path.as_ref() == std::path::Path::new("harness/declared.toml")
            && !file.hidden
        {
            out.inspected(ROW, SideSet::HEAD, id);
        }
    }
    let mut keys = HashMap::new();
    for rule in rules {
        let bytes = rule.store.len()
            + rule.name.len()
            + rule.query.len()
            + rule.evidence.as_ref().map_or(0, String::len);
        view.work().draw(1 + bytes as u64)?;
        *keys.entry((&rule.store, &rule.name)).or_insert(0_usize) += 1;
    }
    out.looked(ROW, rules.len() as u64);
    for rule in rules {
        if keys[&(&rule.store, &rule.name)] > 1
            || !label(&rule.name)
            || !label(&rule.store)
            || !declared_query(&rule.query)
        {
            out.unknown(ROW, Gap::whole(Reason::UnknownForm));
            continue;
        }
        let name = format!("{} / {}", rule.store, rule.name);
        match missing(rule) {
            Some(true) => {
                let message = format!(
                    "Concurrent writes can break {name}. The project declares no constraint, lock or single writer."
                );
                out.finding(ROW, Finding::new(Place::project().named(&name), message));
            }
            Some(false) => (),
            None => out.unknown(ROW, Gap::whole(Reason::UnknownForm)),
        }
    }
    Ok(())
}

fn label(name: &str) -> bool {
    !name.trim().is_empty() && !name.contains(" / ") && !name.chars().any(char::is_control)
}

fn missing(rule: &DataRule) -> Option<bool> {
    let needed = match rule.kind.as_deref()? {
        "growing-set" => false,
        "unique" | "nonnegative-sum" | "foreign-key-with-delete" => true,
        _ => return None,
    };
    match (rule.guard.as_deref(), rule.evidence.as_deref()) {
        (Some("none"), None) => Some(needed),
        (None, None) if !needed => Some(false),
        (Some("constraint" | "transaction-lock" | "single-writer"), Some(item)) if label(item) => {
            Some(false)
        }
        _ => None,
    }
}
