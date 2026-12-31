//! The creating file determines ownership. Only compare simple static SQL.
use super::{
    Answers, Model, Read, Reason, SideSet, View,
    cycles::{ROW, Snapshot},
};
use crate::config::declared::BuildInput;
use crate::engine::answer::{Finding, Gap, Place};
use crate::formats::{FormatKind, SqlKind, SqlStatement};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

fn roots(model: &Model) -> Option<BTreeMap<&Path, &str>> {
    let roots: BTreeMap<_, _> = model
        .services
        .iter()
        .filter_map(|s| Some((Path::new(s.sql_root.as_ref()?), s.name.as_str())))
        .collect();
    let expected = model.services.iter().filter_map(|s| s.sql_root.as_ref());
    if roots.len() != expected.clone().count()
        || expected.clone().any(|dir| !BuildInput::path(dir))
        || roots
            .keys()
            .any(|root| root.ancestors().skip(1).any(|p| roots.contains_key(p)))
    {
        return None;
    }
    Some(roots)
}

pub(super) fn read(
    view: &View<'_>,
    out: &mut Answers<'_>,
    side: SideSet,
    model: &Model,
    report: &mut Snapshot,
) -> Read<()> {
    let Some(roots) = roots(model) else {
        report.sql_gap = Some(Gap::file(&model.path, Reason::UnknownForm));
        return Ok(());
    };
    let input = if side == SideSet::HEAD {
        view.formats()?
    } else {
        let bases = view.base_formats()?;
        let i = (0..bases.len())
            .find(|&n| SideSet::base(n) == side)
            .ok_or(Reason::NoMergeBase)?;
        &bases[i]
    };
    let mut files = BTreeMap::new();
    let mut present = BTreeSet::new();
    view.work()
        .draw((view.sources().files.len() + input.gaps.len() + input.statements.len()) as u64)?;
    for (id, file) in view.sources().numbered() {
        let path = file.path.as_ref();
        if !file.side.has(side)
            || !path
                .extension()
                .is_some_and(|s| s.eq_ignore_ascii_case("sql"))
        {
            continue;
        }
        view.work().draw(path.as_os_str().len() as u64)?;
        let Some(&service) = path.ancestors().skip(1).find_map(|dir| roots.get(dir)) else {
            continue;
        };
        if file.hidden
            || !file.class.may_get_finding()
            || FormatKind::of(path) != Some(FormatKind::Sql)
        {
            report.sql_gap = Some(Gap::file(&file.path, Reason::PartUnread));
            return Ok(());
        }
        files.insert(path, service);
        present.insert(service);
        out.inspected(ROW, side, id);
    }
    if present.len() != roots.len() {
        report.sql_gap = Some(Gap::file(&model.path, Reason::PartUnread));
        return Ok(());
    }
    if let Some(gap) = input
        .gaps
        .iter()
        .find(|g| files.contains_key(g.path.as_ref()))
    {
        report.sql_gap = Some(gap.clone());
        return Ok(());
    }
    let mut owners = BTreeMap::new();
    let mut uses = BTreeMap::new();
    for sql in &input.statements {
        let Some(&service) = files.get(sql.path.as_ref()) else {
            continue;
        };
        view.work()
            .draw((sql.text.len() + sql.tables.len()) as u64)?;
        if !record(sql, service, &mut owners, &mut uses) {
            report.sql_gap = Some(Gap::file(&sql.path, Reason::UnknownForm));
            return Ok(());
        }
    }
    resolve(report, &owners, uses);
    Ok(())
}

fn resolve(
    report: &mut Snapshot,
    owners: &BTreeMap<&str, &str>,
    uses: BTreeMap<(&str, &str), &SqlStatement>,
) {
    for ((user, table), sql) in uses {
        let Some(&owner) = owners.get(table) else {
            report.sql_gap = Some(Gap::file(&sql.path, Reason::UnknownForm));
            continue;
        };
        if owner != user {
            let label = format!("{user} uses {owner} {table}");
            let place = Place::lines(&sql.path, sql.lines).named(&label);
            let hit = Finding::new(
                place,
                "This statement uses a table created by a different service.",
            );
            report
                .tables
                .insert((user.to_owned(), owner.to_owned(), table.to_owned()), hit);
        }
    }
}

fn record<'a>(
    sql: &'a SqlStatement,
    service: &'a str,
    owners: &mut BTreeMap<&'a str, &'a str>,
    uses: &mut BTreeMap<(&'a str, &'a str), &'a SqlStatement>,
) -> bool {
    if sql.text.contains(['"', '`'])
        || sql
            .tables
            .iter()
            .any(|s| s.split('.').count() > 2 || !s.is_ascii())
    {
        return false;
    }
    match sql.kind {
        SqlKind::Create => {
            let mut words = sql.text.split_whitespace();
            if !words
                .next()
                .is_some_and(|s| s.eq_ignore_ascii_case("create"))
                || !words
                    .next()
                    .is_some_and(|s| s.eq_ignore_ascii_case("table"))
            {
                return false;
            }
            let [name] = sql.tables.as_slice() else {
                return false;
            };
            owners.insert(name, service).is_none()
        }
        SqlKind::Select | SqlKind::Insert | SqlKind::Update | SqlKind::Delete => {
            if sql.kind != SqlKind::Select && sql.tables.is_empty() {
                return false;
            }
            for table in &sql.tables {
                uses.entry((service, table)).or_insert(sql);
            }
            true
        }
        SqlKind::Alter | SqlKind::Drop | SqlKind::Other => false,
    }
}
