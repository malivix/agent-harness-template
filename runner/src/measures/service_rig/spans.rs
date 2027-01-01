//! Compare workload traces with the effective project declarations.
use super::{Answers, MeasureId, NAME, Reason, View, tool_reports};
use crate::adapters::TraceObservation as Observation;
use crate::config::declared::Declared;
use crate::engine::answer::{Amount, BaseMatch, BaseValue, Finding, Place, Rests, Sides, Value};
use std::collections::{BTreeMap, BTreeSet};

const TAIL: MeasureId = MeasureId("fan-out-tail");
const PARENTS: MeasureId = MeasureId("broken-traces");
const LINKS: MeasureId = MeasureId("undeclared-service-links");
pub(super) const ROWS: &[MeasureId] = &[TAIL, PARENTS, LINKS];

type Edges = BTreeSet<(String, String)>;

fn calls(view: &View<'_>, d: &Declared) -> Result<Edges, Reason> {
    let mut names = BTreeSet::new();
    let mut edges = Edges::new();
    for s in &d.services {
        view.work().draw(s.calls.len() as u64 + 1)?;
        if !names.insert(&s.name) {
            return Err(Reason::UnclearLink);
        }
        for call in &s.calls {
            edges.insert((s.name.clone(), call.to.clone()));
        }
    }
    Ok(edges)
}

struct Link {
    place: Place,
    edge: (String, String),
    prior: Vec<bool>,
    traced: bool,
    in_code: bool,
}

fn links(view: &View<'_>, out: &mut Answers<'_>, items: Vec<Link>) -> Result<(), Reason> {
    let model = view.declared()?;
    if model.services.is_empty() {
        return Err(Reason::NothingDeclared);
    }
    let allowed = calls(view, model)?;
    let history = view
        .base_declared()?
        .iter()
        .map(|d| calls(view, d))
        .collect::<Result<Vec<_>, _>>()?;
    let observed = items.iter().filter(|x| x.traced).count();
    let matched = items.iter().filter(|x| x.traced && x.in_code).count();
    let extracted = items.iter().filter(|x| x.in_code).count();
    let mut missing = 0;
    for link in items {
        if link.prior.len() != history.len() {
            return Err(Reason::NoBaseReport);
        }
        if allowed.contains(&link.edge) {
            continue;
        }
        missing += 1;
        let source = match (link.traced, link.in_code) {
            (true, true) => "trace and code",
            (true, false) => "trace",
            (false, true) => "code",
            _ => return Err(Reason::UnknownForm),
        };
        let recall = if observed == 0 {
            "No traced calls to compare.".into()
        } else {
            format!("The code reader matched {matched} of {observed} traced links.")
        };
        let mut hit = Finding::new(
            link.place,
            format!("The {source} includes an undeclared call. {recall}"),
        );
        hit.at_base = history
            .iter()
            .zip(link.prior)
            .map(|(old, seen)| BaseMatch::from(seen && !old.contains(&link.edge)))
            .collect();
        out.finding(LINKS, hit);
    }
    out.completed_test(
        LINKS,
        "links",
        BTreeMap::from([
            ("observed", observed),
            ("matched", matched),
            ("in_code", extracted),
            ("undeclared", missing),
        ]),
    );
    Ok(())
}

fn tail(out: &mut Answers<'_>, place: Place, now: f64, counts: [u32; 3], prior: Vec<Option<f64>>) {
    let [width, slow, total] = counts;
    let value = |x| Value::exact(Amount::Number(x));
    let bases = prior
        .into_iter()
        .map(|p| {
            p.map_or(BaseValue::Unknown(Reason::NoBaseReport), |v| {
                BaseValue::same(value(v))
            })
        })
        .collect();
    let note = format!(
        "Up to {width} calls overlapped. {slow} of {total} calls were slow. The estimate assumes independent delays."
    );
    out.explain(TAIL, &place, note);
    out.value(
        TAIL,
        place,
        Sides {
            head: value(now),
            bases,
        },
        Rests::OnPlace,
    );
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>, row: MeasureId) -> Result<(), Reason> {
    let Some(report) = tool_reports::for_grouping(view, out, row, NAME.0)? else {
        return Ok(());
    };
    let mut edges = Vec::new();
    let expected = tool_reports::expected_bases(view);
    for fact in report.facts_of(row.0) {
        let data: Observation = serde_json::from_str(tool_reports::payload(view, fact)?)
            .map_err(|_error| Reason::UnknownForm)?;
        let place = tool_reports::place_of(fact);
        match (row, data) {
            (TAIL, Observation::MissingParent) => {
                out.unresolved_item(row, place.gap(Reason::UnclearLink));
            }
            (
                TAIL,
                Observation::Tail {
                    width,
                    slow,
                    total,
                    prior,
                },
            ) => {
                if prior.len() != expected {
                    return Err(Reason::NoBaseReport);
                }
                tail(out, place, fact.value, [width, slow, total], prior);
            }
            (
                PARENTS,
                Observation::Parents {
                    missing,
                    total,
                    prior,
                },
            ) => {
                if prior.len() != expected {
                    return Err(Reason::NoBaseReport);
                }
                let name = fact.name.as_deref().ok_or(Reason::UnknownForm)?;
                out.completed_test(
                    row,
                    name,
                    BTreeMap::from([("total", total as usize), ("missing", missing as usize)]),
                );
                if missing > 0 {
                    let mut hit = Finding::new(
                        place,
                        format!("{missing} of {total} spans lack a parent in their own trace."),
                    );
                    hit.at_base = prior.into_iter().map(BaseMatch::from).collect();
                    out.finding(row, hit);
                }
            }
            (
                LINKS,
                Observation::Edge {
                    from,
                    to,
                    in_code,
                    traced,
                    prior,
                },
            ) => {
                edges.push(Link {
                    place,
                    edge: (from, to),
                    prior,
                    traced,
                    in_code,
                });
            }
            (PARENTS | LINKS, Observation::Inventory) => {}
            _ => return Err(Reason::UnknownForm),
        }
    }
    if row == LINKS && report.left_out_of(row.0).next().is_none() {
        links(view, out, edges)?;
    }
    Ok(())
}
