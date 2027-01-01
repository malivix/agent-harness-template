//! Our classification of the catalog, not an assessment of product quality.
use crate::engine::answer::{Finding, Place, Reason};
use crate::measures::{Answers, MeasureId, Row, View};
use std::collections::BTreeSet;

pub(super) const ROW: MeasureId = MeasureId("iso-25010-cover");
const NAMES: [&str; 9] = [
    "Functional suitability",
    "Performance efficiency",
    "Compatibility",
    "Interaction capability",
    "Reliability",
    "Security",
    "Maintainability",
    "Flexibility",
    "Safety",
];

// One primary characteristic per check. The model check cannot cover itself.
fn characteristic(row: &Row) -> Option<&'static str> {
    match row.id.0 {
        "iso-25010-cover" => return None,
        "flashing" => return Some("Safety"),
        "script-size" | "web-vitals" => return Some("Performance efficiency"),
        _ => {}
    }
    Some(match row.text.area.as_str() {
        "Performance" => "Performance efficiency",
        "Services and API" => "Compatibility",
        "User interface, accessibility and web" => "Interaction capability",
        "Error handling"
        | "Messaging and distributed consistency"
        | "Reliability growth"
        | "Resilience, observability and operations"
        | "Runtime checkers and concurrency" => "Reliability",
        "Security" | "Privacy" | "Supply chain and dependencies" => "Security",
        "Configuration and infrastructure as code" => "Flexibility",
        "Data quality and machine learning"
        | "Exhaustiveness: is every path clear?"
        | "Formal methods"
        | "Mutation"
        | "Property tests and fuzzing"
        | "Tests: coverage and input space"
        | "Tests: result, stability and what they check"
        | "Requirements, process and review" => "Functional suitability",
        "Architecture, graphs and modularity"
        | "Build and CI"
        | "Code written by agents"
        | "Cohesion and object orientation"
        | "Copies and dead code"
        | "Coupling"
        | "Data flow in a function"
        | "Databases"
        | "Git history and people"
        | "Information theory"
        | "Language and type safety"
        | "Naming, readability and documents"
        | "Quality models"
        | "Size and complexity"
        | "Trust in the checks" => "Maintainability",
        _ => return None,
    })
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let mut missing = BTreeSet::from(NAMES);
    let rows = view.catalog()?.rows();
    view.work().draw(rows.len() as u64)?;
    for row in rows {
        if row.id != ROW && !row.text.off && row.is_built() {
            missing.remove(characteristic(row).ok_or(Reason::UnknownForm)?);
        }
    }
    let today = crate::clock::utc_time(crate::clock::now());
    for a in &view.declared()?.allowed {
        view.work().draw(1 + a.reason.len() as u64)?;
        if a.row == ROW.0
            && !a.reason.trim().is_empty()
            && a.until.as_deref().is_none_or(|d| d >= &today[..10])
        {
            missing.remove(a.place.as_str());
        }
    }
    out.looked(ROW, NAMES.len() as u64);
    for name in missing {
        out.finding(
            ROW,
            Finding::new(
                Place::project().named(name),
                format!("No enabled check covers {name}."),
            ),
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_other_row_has_a_characteristic() {
        let catalog = crate::measures::Catalog::load().unwrap();
        for row in catalog.rows().iter().filter(|r| r.id != super::ROW) {
            assert!(
                super::characteristic(row).is_some_and(|c| super::NAMES.contains(&c)),
                "{:?}",
                row.id
            );
        }
    }
}
