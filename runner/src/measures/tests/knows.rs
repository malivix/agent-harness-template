//! The row `code-knows-test`: new product code that asks whether a test runs, or compares with a
//! value that only a test has.
//!
//! A value counts when it looks like the name of a case: letters and digits, and nowhere else in
//! the product. A constant of the domain can still look like that.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use super::facts::runner_names;
use super::{Answers, MeasureId, View};
use crate::engine::Project;
use crate::engine::answer::{BaseMatch, Finding, LineRange, Place, Reason};
use crate::engine::facts::{
    ChangedFile, FileRecord, FunctionFlags, Literal, LiteralUse, NameId, PathClass, SourceFile,
};

pub(super) const ROW: MeasureId = MeasureId("code-knows-test");

/// The shortest value that can be the name of a case.
const SHORTEST: usize = 6;

/// How often a value stands in the code, and where a test has it.
#[derive(Clone, Copy, Debug, Default)]
struct Uses<'a> {
    product: usize,
    test: Option<(&'a SourceFile, u32)>,
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let bases = view.bases()?;
    out.looked(ROW, 0);
    let mut names = Vec::new();
    let mut values = Vec::new();
    let changed: BTreeMap<&Path, &ChangedFile> = view
        .change()?
        .files
        .iter()
        .map(|own| (&*own.path, own))
        .collect();
    for record in view.head().records() {
        let Some(file) = view.sources().file(record.file) else {
            continue;
        };
        let Some(changed) = changed.get(&*file.path) else {
            continue;
        };
        // `vitest.config.ts` is a part of the runner.
        let is_config = |own: &str| own.contains(".config.");
        let is_config = file.path.to_str().is_some_and(is_config);
        if file.class != PathClass::Product || is_config {
            continue;
        }
        let is_new = |line| changed.touches(LineRange::one(line));
        out.looked(ROW, record.literals.len() as u64);
        view.work()
            .draw((record.literals.len() + record.notes.len()) as u64)?;
        let asked = runner_names(record).filter(|(_, line)| is_new(*line));
        names.extend(asked.map(|(name, line)| (file, name, line)));
        let fresh = compared(record)
            .filter(|own| is_new(own.line) && is_case_name(inner(view.head(), own.text)));
        values.extend(fresh.map(|own| (file, own.text, own.line)));
    }
    let mut before = Vec::with_capacity(bases.len());
    for base in bases {
        before.push(if names.is_empty() && values.is_empty() {
            BTreeSet::new()
        } else {
            known(view, base)?
        });
    }
    let mut report = |file: &SourceFile, name: NameId, line: u32, text: String| {
        let place = Place::lines(&file.path, LineRange::one(line));
        let mut finding = Finding::new(place, text);
        let is_there = before.iter().map(|known| known.contains(&name));
        finding.at_base = is_there.map(BaseMatch::from).collect();
        out.finding(ROW, finding);
    };
    let uses = uses(view, values.iter().map(|&(_, text, _)| text))?;
    for (file, name, line) in names {
        let text = format!(
            "this asks `{}`, so it knows that a test runs",
            view.head().name(name)
        );
        report(file, name, line, text);
    }
    for (file, name, line) in values {
        let value = inner(view.head(), name);
        let Some(Uses {
            product: 1,
            test: Some((test, at)),
        }) = uses.get(value)
        else {
            continue;
        };
        let text = format!(
            "this compares with `{value}`, which else only the test {}:{at} has",
            test.path.display()
        );
        report(file, name, line, text);
    }
    Ok(())
}

/// The literals that product code compares with.
fn compared(record: &FileRecord) -> impl Iterator<Item = &Literal> {
    record.literals.iter().filter(|own| {
        matches!(own.usage, LiteralUse::Compared | LiteralUse::Pattern) && !is_in_test(record, own)
    })
}

fn is_in_test(record: &FileRecord, own: &Literal) -> bool {
    let function = own
        .function
        .and_then(|row| record.functions.get(row.index()));
    function.is_some_and(|function| function.flags.has(FunctionFlags::TEST))
}

/// What the product code of a merge base knew already, wherever it stood.
fn known(view: &View<'_>, base: &Project) -> Result<BTreeSet<NameId>, Reason> {
    let mut found = BTreeSet::new();
    for record in base.records() {
        view.work()
            .draw((record.literals.len() + record.notes.len()) as u64)?;
        let file = view.sources().file(record.file);
        if file.is_some_and(|file| file.class == PathClass::Product) {
            found.extend(runner_names(record).map(|(name, _)| name));
            found.extend(compared(record).map(|own| own.text));
        }
    }
    Ok(found)
}

/// Where the values stand in all of the code.
fn uses<'a>(
    view: &View<'a>,
    wanted: impl Iterator<Item = NameId>,
) -> Result<BTreeMap<&'a str, Uses<'a>>, Reason> {
    let head = view.head();
    let mut found: BTreeMap<_, _> = wanted
        .map(|name| (inner(head, name), Uses::default()))
        .collect();
    if found.is_empty() {
        return Ok(found);
    }
    for record in head.records() {
        view.work().draw(record.literals.len() as u64)?;
        let Some(file) = view.sources().file(record.file) else {
            continue;
        };
        for own in &record.literals {
            let Some(uses) = found.get_mut(inner(head, own.text)) else {
                continue;
            };
            if file.class == PathClass::Test || is_in_test(record, own) {
                uses.test = uses.test.or(Some((file, own.line)));
            } else {
                uses.product += 1;
            }
        }
    }
    Ok(found)
}

/// The text without its quotes, because two languages and two authors quote differently.
fn inner(project: &Project, name: NameId) -> &str {
    project.name(name).trim_matches(['"', '\'', '`'])
}

/// `SHA-512`, `AES-256-GCM`: the name of a standard, which code and test both have to know.
fn is_standard(value: &str) -> bool {
    let end = value.find(|own: char| !own.is_ascii_alphabetic());
    let (first, rest) = value.split_at(end.unwrap_or(value.len()));
    let is_known = STANDARDS.iter().any(|own| first.eq_ignore_ascii_case(own));
    is_known
        && rest
            .trim_start_matches(['-', '_'])
            .starts_with(|own: char| own.is_ascii_digit())
}

/// The first letters of the names of standards that go on with a number.
#[rustfmt::skip]
const STANDARDS: &[&str] = &[
    "AES", "CP", "CRC", "ES", "HS", "HTTP", "IEEE", "ISO", "MD", "PS", "RFC", "RS", "RSA", "SHA",
    "TLS", "UTF", "WINDOWS",
];

fn is_case_name(value: &str) -> bool {
    let has = |is: fn(&char) -> bool| value.chars().any(|own| is(&own));
    value.len() >= SHORTEST
        && has(char::is_ascii_alphabetic)
        && has(char::is_ascii_digit)
        && !has(|own| own.is_whitespace())
        && !value.starts_with(|own: char| own.is_ascii_digit())
        && !is_standard(value)
        // `\\uD800` is one sign and no name.
        && !value.contains('\\')
}
