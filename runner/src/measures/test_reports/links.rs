//! The rows that join a declared promise with the test that keeps it.

use std::collections::BTreeMap;

use toml::Value;

use super::{Answers, MeasureId, NAME, View, evidence, gap};
use crate::adapters::Evidence;
use crate::engine::answer::{Finding, Gap, LineRange, Place, Reason};
use crate::formats::{Document, Heading};

/// How the ID of a requirement starts. Other records, such as decisions, have IDs in this form
/// too and need no test.
const KINDS: [&str; 4] = ["REQ", "FR", "NFR", "AC"];

/// What a person writes below a requirement that no test can check.
const BY_HAND: &str = "checked by hand";

/// Each test of the reports, with true when no attempt of it failed.
fn tests(evidence: &Evidence, row: MeasureId) -> BTreeMap<&str, bool> {
    let mut found = BTreeMap::new();
    for fact in evidence.facts_of(row.0) {
        if let Some(name) = fact.name.as_deref() {
            *found.entry(name).or_insert(true) &= fact.value == 0.0;
        }
    }
    found
}

/// Requirements that this change adds or alters and that no passing test names.
pub(super) fn requirements(view: &View<'_>, answers: &mut Answers<'_>) {
    let row = MeasureId("requirement-test-links");
    let Some(evidence) = evidence(view, answers, row, NAME) else {
        return;
    };
    let (formats, change) = match view.formats().and_then(|own| Ok((own, view.change()?))) {
        Ok(both) => both,
        Err(reason) => return answers.unknown(row, Gap::whole(reason)),
    };
    if let Err(reason) = &change.bases {
        // Nobody knows which requirements belong to this change.
        return answers.unknown(row, Gap::whole(*reason));
    }
    for own in &formats.gaps {
        if own.path.extension().is_some_and(|ending| ending == "md") {
            answers.unknown(row, own.clone());
        }
    }
    let tests = tests(evidence, row);
    let passed: Vec<String> = tests
        .iter()
        .filter(|(_, is_good)| **is_good)
        .map(|(name, _)| plain(name))
        .collect();
    for document in &formats.documents {
        let Some(file) = change.files.iter().find(|file| file.path == document.path) else {
            continue;
        };
        let changed = open_requirements(document)
            .filter(|(heading, _)| file.touches(LineRange::one(heading.line)));
        for (heading, id) in changed {
            let has_test = passed.iter().any(|name| name.contains(&plain(id)));
            if !has_test {
                let place = Place::lines(&document.path, LineRange::one(heading.line)).named(id);
                answers.finding(row, Finding::new(place, "no passing test names it"));
            }
        }
    }
}

/// The headings with the ID of a requirement that nobody checks by hand.
fn open_requirements(document: &Document) -> impl Iterator<Item = (&Heading, &str)> {
    let headings = &document.headings;
    headings.iter().enumerate().filter_map(|(place, heading)| {
        let id = id_of(&heading.text)?;
        let end = headings.get(place + 1).map_or(u32::MAX, |next| next.line);
        let mut below = document
            .paragraphs
            .iter()
            .filter(|paragraph| (heading.line..end).contains(&paragraph.lines.first));
        let is_by_hand = below.any(|own| own.text.to_lowercase().contains(BY_HAND));
        (!is_by_hand).then_some((heading, id))
    })
}

/// The ID in a heading, such as `REQ-12`.
fn id_of(text: &str) -> Option<&str> {
    let mut words = text.split(|own: char| !own.is_ascii_alphanumeric() && own != '-');
    words.find(|word| {
        let parts = word.split_once('-');
        parts.is_some_and(|(kind, number)| {
            let is_number = !number.is_empty() && number.bytes().all(|own| own.is_ascii_digit());
            KINDS.contains(&kind) && is_number
        })
    })
}

/// Small letters with one `_` between and around the words, so `REQ-1` is in `test_req_1` and not
/// in `test_req_12`.
fn plain(name: &str) -> String {
    let mut plain = String::from("_");
    for own in name.chars() {
        if own.is_alphanumeric() {
            plain.extend(own.to_lowercase());
        } else if !plain.ends_with('_') {
            plain.push('_');
        }
    }
    if !plain.ends_with('_') {
        plain.push('_');
    }
    plain
}

/// Declared threats whose test did not pass.
///
/// They stand in `harness/declared.toml` as the table `threats`: the column `boundary`, and the
/// name of the test as the answer `then`.
pub(super) fn threats(view: &View<'_>, answers: &mut Answers<'_>) {
    let row = MeasureId("threats-with-test");
    let Some(evidence) = evidence(view, answers, row, NAME) else {
        return;
    };
    let declared = match view.declared() {
        Ok(declared) => declared,
        Err(reason) => return answers.unknown(row, Gap::whole(reason)),
    };
    let mut tables = declared.tables.iter();
    let table = tables.find(|table| table.name == "threats" && !table.rows.is_empty());
    let Some(table) = table else {
        return answers.unknown(row, Gap::whole(Reason::NothingDeclared));
    };
    let tests = tests(evidence, row);
    for entry in &table.rows {
        let word = |key: &str| entry.get(key).and_then(Value::as_str);
        let (Some(boundary), Some(test)) = (word("boundary"), word("then")) else {
            answers.unknown(row, gap("harness/declared.toml", Reason::UnknownForm));
            continue;
        };
        let text = match tests.get(test) {
            Some(true) => continue,
            Some(false) => format!("its test `{test}` failed"),
            None => format!("its test `{test}` did not run"),
        };
        let place = Place::project().named(boundary);
        answers.finding(row, Finding::new(place, text));
    }
}

#[cfg(test)]
mod tests;
