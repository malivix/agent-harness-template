//! Observations at changed integer comparisons.
use super::{BOUNDARY, CELLS, DISTANCE, Group};
use crate::engine::answer::{Amount, Finding, LineRange, Place, Reason, Sides, Value};
use crate::engine::facts::ChangedFile;
use crate::measures::{Answers, MeasureId};

impl Group<'_> {
    pub(super) fn comparisons(
        &self,
        row: MeasureId,
        change: &ChangedFile,
        place: &Place,
        out: &mut Answers<'_>,
    ) -> Result<Vec<(u64, Finding)>, Reason> {
        let mut distances = Vec::new();
        let bounds = place.lines.ok_or(Reason::UnknownForm)?;
        for (&unit, fact) in &self.values {
            let line = unit.parse::<u32>().map_err(|_error| Reason::UnknownForm)?;
            let n = self.count(unit)?;
            if !(bounds.first..=bounds.last).contains(&line) {
                return Err(Reason::UnknownForm);
            }
            let mut site = place.clone();
            let lines = LineRange::one(line);
            site.lines = Some(lines);
            if row != CELLS && !change.touches(lines) {
                if !change.removed.is_empty() {
                    out.unknown(row, site.gap(Reason::UnclearLink));
                }
                continue;
            }
            match row {
                BOUNDARY if n <= 7 => boundary(n, site, out),
                CELLS if n < 7 => cells(n, site, out),
                DISTANCE if n == 0 && fact.text.is_none() => {}
                DISTANCE if n > 0 && u32::try_from(n).is_ok() => {
                    let Some(side @ ("true" | "false")) = fact.text.as_deref() else {
                        return Err(Reason::UnknownForm);
                    };
                    let name = site.name.as_deref().ok_or(Reason::UnknownForm)?;
                    let label = format!("{name} {side}");
                    let distance = Amount::Share {
                        part: n,
                        whole: n + 1,
                    };
                    let text = format!(
                        "No test took the {side} branch. Its nearest distance was {n}/{}.",
                        n + 1
                    );
                    let mut hit = Finding::new(site.named(&label), text);
                    hit.sides = Sides::head(Value::exact(distance));
                    distances.push((n, hit));
                }
                _ => return Err(Reason::UnknownForm),
            }
        }
        Ok(distances)
    }
}

fn boundary(seen: u64, site: Place, out: &mut Answers<'_>) {
    if seen & 2 != 0 {
        return;
    }
    let neighbors = match seen {
        1 => "Only the value just below ran.",
        4 => "Only the value just above ran.",
        5 => "Both neighboring values ran.",
        _ => "Neither neighboring value ran.",
    };
    let mut hit = Finding::new(
        site,
        format!("No test used the exact boundary. {neighbors}"),
    );
    hit.sides = Sides::head(Value::count(1));
    out.finding(BOUNDARY, hit);
}

fn cells(missing: u64, site: Place, out: &mut Answers<'_>) {
    if missing == 0 {
        return;
    }
    let labels: Vec<_> = [(1, "below"), (2, "at"), (4, "above")]
        .into_iter()
        .filter_map(|(bit, label)| (missing & bit != 0).then_some(label))
        .collect();
    let mut hit = Finding::new(
        site,
        format!(
            "No test used an input {} the boundary.",
            labels.join(" or ")
        ),
    );
    hit.sides = Sides::head(Value::count(labels.len() as u64));
    out.finding(CELLS, hit);
}

#[test]
fn changing_only_a_return_still_asks_for_empty_cells() {
    use crate::engine::Work;
    use crate::engine::facts::{ChangeStatus, FactSet};
    use crate::measures::Catalog;
    use std::sync::Arc;
    let catalog = Catalog::load().unwrap();
    let mut answers = Answers::new(&[catalog.find(CELLS.0).unwrap()]);
    let fact = serde_json::from_str(r#"{"row":"cell-table","item":"case","value":3}"#).unwrap();
    let group = Group {
        item: "case",
        values: [("2", &fact)].into(),
    };
    let change = ChangedFile {
        path: Arc::from(std::path::Path::new("source.py")),
        old_path: None,
        status: ChangeStatus::Modified,
        added: vec![LineRange::one(3)],
        removed: vec![LineRange::one(3)],
    };
    let place = Place::lines(&change.path, LineRange { first: 1, last: 4 }).named("classify");
    answers.looked(CELLS, 1);
    group
        .comparisons(CELLS, &change, &place, &mut answers)
        .unwrap();
    let rows = answers.finish(Ok(()), &Work::new(100, None, FactSet::ALL));
    assert_eq!(rows[0].answers.findings.len(), 1);
    assert_eq!(
        rows[0].answers.findings[0].place.lines,
        Some(LineRange::one(2))
    );
}
