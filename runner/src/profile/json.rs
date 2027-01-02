//! `profile.json`: everything that is known of each row, one row on each line.

use std::io::{self, Write};

use serde_json::{Value as Json, json};

use super::standing::{self, Standing};
use crate::engine::answer::{
    Amount, BaseValue, Bound, Claim, Finding, Gap, LineRange, Newness, Origin, Outcome, PairKind,
    Value,
};
use crate::ledger::verdicts::FindingKey;
use crate::measures::{Catalog, Judged, Level, Row};
use crate::walk::path_text;

/// Writes the rows as they stand in `rows`, then those of the list that are not built.
pub(super) fn write(
    rows: &[(&Row, &Judged)],
    catalog: &Catalog,
    out: &mut impl Write,
) -> io::Result<()> {
    writeln!(out, "{{\"format\": 1, \"rows\": [")?;
    let rows = rows.iter().map(|(row, judged)| of_row(row, judged));
    list(rows, out)?;
    writeln!(out, "], \"not_built\": [")?;
    let not_built = catalog.not_built().iter().map(
        |row| json!({"row": row.id.0, "name": row.name, "area": row.area, "reason": row.reason}),
    );
    list(not_built, out)?;
    writeln!(out, "]}}")
}

fn list(all: impl Iterator<Item = Json>, out: &mut impl Write) -> io::Result<()> {
    for (at, one) in all.enumerate() {
        let comma = if at == 0 { "" } else { "," };
        writeln!(out, "{comma}{one}")?;
    }
    Ok(())
}

fn of_row(row: &Row, judged: &Judged) -> Json {
    let text = &row.text;
    let mut all = json!({
        "row": row.id.0,
        "name": text.name,
        "area": text.area,
        "level": level(judged.level),
        "highest_level": level(text.level),
        "limit": text.threshold,
        "trust": text.trust,
        "unknown_when": text.unknown_when,
        "proof": row.proof.as_ref().map(|proof| {
            json!({"experiment": proof.experiment, "shown": proof.shown, "date": proof.date})
        }),
        "tried_in_findings": text.tried,
    });
    let gaps = |open: &[Gap]| open.iter().map(gap).collect::<Json>();
    let (more, origin) = match &judged.outcome {
        Outcome::Found {
            bound,
            open,
            origin,
            ..
        } => {
            let found = standing::findings(row, judged);
            let found: Json = found.map(|one| finding(row, one)).collect();
            let more = found_fields(*bound, found, gaps(open));
            (more, Some(origin))
        }
        Outcome::Clear { examined, origin } => (
            json!({"outcome": "clear", "examined": examined}),
            Some(origin),
        ),
        Outcome::Unchanged { others, origin } => (
            json!({"outcome": "unchanged", "others": others}),
            Some(origin),
        ),
        Outcome::NoneNew {
            examined,
            open,
            origin,
        } => (
            json!({"outcome": "none new", "examined": examined, "open": gaps(open)}),
            Some(origin),
        ),
        Outcome::Unknown { why, open, origin } => {
            let why: Vec<&str> = why.iter().map(|reason| reason.text()).collect();
            (
                json!({"outcome": "unknown", "why": why, "open": gaps(open)}),
                Some(origin),
            )
        }
        Outcome::NotHere => (json!({"outcome": "not here"}), None),
    };
    join(&mut all, more);
    details(&mut all, judged);
    if let Some(Origin::Stored { oldest }) = origin {
        join(&mut all, json!({"stored_since": oldest}));
    }
    all
}

fn details(all: &mut Json, judged: &Judged) {
    if !judged.library_choices.is_empty() {
        all["library_choices"] = json!(judged.library_choices);
    }
    if judged.row == crate::measures::architecture::ROW {
        all["sources"] = json!(crate::measures::architecture::SOURCES.map(|(id, _)| id.0));
    }
    if !judged.test_runs.is_empty() {
        all["test_runs"] = json!(&judged.test_runs);
    }
    if let Some((part, whole)) = judged.startup {
        join(
            all,
            json!({"startup":{"part":part,"whole":whole,"real_values":"unknown"}}),
        );
    }
    for (field, places) in [
        ("test_only", &judged.test_only),
        ("declared_breaks", &judged.declared_breaks),
        ("covered_by_default", &judged.covered_by_default),
    ] {
        if places.is_empty() {
            continue;
        }
        let entries: Json = places
            .iter()
            .map(|place| {
                json!({
                    "path":place.path.as_deref().map(path_text),
                    "lines":lines(place.lines),
                    "item":place.name.as_deref(),
                })
            })
            .collect();
        all[field] = entries;
    }
}

/// Puts the fields of `more` into `all`.
fn join(all: &mut Json, more: Json) {
    if let (Json::Object(all), Json::Object(more)) = (all, more) {
        all.extend(more);
    }
}

fn finding(row: &Row, (found, newness, standing): (&Finding, &Newness, Standing)) -> Json {
    let place = &found.place;
    let mut all = json!({
        "key": FindingKey::new(row.id, found).0,
        "path": place.path.as_deref().map(path_text),
        "lines": lines(place.lines),
        "item": place.name.as_deref(),
        "text": found.text,
        "worse": match standing {
            Standing::Worse => "yes",
            Standing::Open => "not known",
            Standing::Counted => "only counted",
            Standing::Fine => "no",
        },
        "new": match newness {
            Newness::New => "yes",
            Newness::Old => "no",
            Newness::NotKnown(_) => "not known",
            Newness::NotAsked => "not asked",
        },
    });
    if let Some(question) = &found.question {
        join(
            &mut all,
            json!({"question":{
                "key":question.key,
                "status":question.status,
                "remaining":question.remaining
            }}),
        );
    }
    if let Some(rule) = found.also_reported_by {
        join(&mut all, json!({"also_reported_by": rule}));
    }
    if let Newness::NotKnown(why) = newness {
        join(&mut all, json!({"new_open": gap(why)}));
    }
    if row.text.claim == Claim::Value {
        all["before"] = found.sides.bases.iter().map(before).collect();
        all["value"] = value(found.sides.head);
    }
    all
}

fn before(base: &BaseValue) -> Json {
    match base {
        BaseValue::Known {
            value: known,
            pair,
            path,
        } => {
            let pair = match pair {
                PairKind::Same => "same",
                PairKind::Moved => "moved",
                PairKind::Guessed => "guessed",
            };
            json!({"value": value(*known), "pair": pair, "path": path.as_deref().map(path_text)})
        }
        BaseValue::Absent => json!({"value": null, "why": "it was not there"}),
        BaseValue::Unknown(reason) => json!({"value": null, "why": reason.text()}),
    }
}

fn value(value: Value) -> Json {
    let mut all = json!({
        "text": value.to_string(),
        "number": value.amount.as_number(),
        "bound": bound_name(value.bound),
    });
    if let Amount::Share { part, whole } = value.amount {
        join(&mut all, json!({"part": part, "whole": whole}));
    }
    all
}

fn gap(gap: &Gap) -> Json {
    json!({"path": path_text(&gap.path), "lines": lines(gap.lines), "why": gap.reason.text()})
}

fn lines(lines: Option<LineRange>) -> Option<[u32; 2]> {
    lines.map(|lines| [lines.first, lines.last])
}

fn bound_name(bound: Bound) -> &'static str {
    match bound {
        Bound::Exact => "exact",
        Bound::AtLeast | Bound::AtMost | Bound::Estimate => bound.words().trim_end(),
    }
}

pub(super) fn level(level: Level) -> &'static str {
    match level {
        Level::Off => "off",
        Level::Weak => "weak",
        Level::Medium => "medium",
        Level::Strong => "strong",
    }
}

fn found_fields(bound: Bound, found: Json, open: Json) -> Json {
    // json! serializes even an existing JSON value, duplicating every finding.
    let mut fields = json!({"outcome": "found", "bound": bound_name(bound)});
    fields["found"] = found;
    fields["open"] = open;
    fields
}

#[test]
fn a_large_list_of_findings_moves_into_the_report_without_a_second_copy() {
    let found = json!([{"item": "price"}]);
    let first = found.as_array().unwrap().as_ptr();
    let fields = found_fields(Bound::Exact, found, json!([]));
    assert_eq!(fields["found"].as_array().unwrap().as_ptr(), first);
}
