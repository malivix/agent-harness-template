//! A project may identify two columns to compare or supply dependencies
//! for a table. A matching name on its own does not show duplication.
mod closure;
use super::{Answers, BaseMatch, Finding, NORMAL, Place, Prompts, Reason, View};
use crate::config::declared::ColumnRule;
use crate::engine::Work;
use std::collections::{BTreeMap, BTreeSet};

pub(super) fn answer(
    view: &View<'_>,
    out: &mut Answers<'_>,
    prompts: &mut Prompts,
) -> Result<(), Reason> {
    let settings = view.declared()?;
    if settings.column_rules.is_empty() {
        return Err(Reason::NothingDeclared);
    }
    let mut seen = BTreeSet::new();
    for rule in &settings.column_rules {
        view.work().draw(1 + settings.databases.len() as u64)?;
        if !seen.insert((&rule.database, &rule.table))
            || !settings.databases.iter().any(|db| db.name == rule.database)
        {
            return Err(Reason::UnclearLink);
        }
    }
    super::super::schema::column_changes(view, out, NORMAL, |db, fields, added| {
        view.work().draw(settings.column_rules.len() as u64)?;
        let mut pending = Vec::new();
        for rule in settings
            .column_rules
            .iter()
            .filter(|r| r.database == db.name)
        {
            pending.extend(questions(view.work(), rule, fields, added)?);
        }
        for hit in pending {
            prompts.add(NORMAL, hit, None);
        }
        Ok(())
    })
}

fn questions(
    work: &Work,
    rule: &ColumnRule,
    fields: &BTreeMap<String, Place>,
    added: &BTreeSet<String>,
) -> Result<Vec<Finding>, Reason> {
    work.draw((1 + fields.len() + rule.compare.len()) as u64)?;
    let columns: BTreeSet<_> = fields
        .keys()
        .filter_map(|s| s.rsplit_once('.'))
        .filter_map(|(table, field)| (table == rule.table).then_some(field))
        .collect();
    if columns.is_empty() || (!rule.complete && rule.compare.is_empty()) {
        return Err(Reason::PartUnread);
    }
    let mut sources = BTreeMap::new();
    for pair in &rule.compare {
        let own = format!("{}.{}", rule.table, pair.field);
        if !columns.contains(pair.field.as_str())
            || !fields.contains_key(&pair.other)
            || pair.other == own
            || sources
                .insert(pair.field.as_str(), pair.other.as_str())
                .is_some()
        {
            return Err(Reason::UnclearLink);
        }
    }
    let dependencies = closure::violations(work, rule, &columns)?;
    let mut hits = Vec::new();
    for column in columns {
        let name = format!("{}.{column}", rule.table);
        if !added.contains(&name) {
            continue;
        }
        let text = if let Some(source) = sources.get(column) {
            format!(
                "Does {name} store the same fact as {source}, or does it preserve a separate value?"
            )
        } else if let Some(by) = dependencies.get(column) {
            format!(
                "The declared fields ({by}) determine {name} without identifying a row. Is this fact already stored elsewhere?"
            )
        } else {
            continue;
        };
        let at = fields
            .get(&name)
            .ok_or(Reason::UnclearLink)?
            .clone()
            .named(&format!("{}:{name}", rule.database));
        let mut hit = Finding::new(at, text);
        hit.at_base.push(BaseMatch::NotThere);
        hits.push(hit);
    }
    Ok(hits)
}
