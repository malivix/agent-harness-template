//! Read recordings from a trusted test step. Never execute a reported command.
mod basis;
mod data;
mod linear;
mod loops;
mod prime;
#[cfg(test)]
mod tests;
mod trace;

use super::tool_reports::{REPORT, text_of};
use super::{Adapter, Evidence, EvidenceFact, LeftOut, Request, Room};
use crate::engine::answer::Reason;
use crate::exit::HarnessError;
use std::path::Path;
use trace::Record;
pub(crate) use trace::fallback::fallback_form;

pub(super) const ADAPTER: CountedCopy = CountedCopy;
#[derive(Clone, Copy, Debug)]
pub(super) struct CountedCopy;

const GROWTH: &str = "property-test-growth";
const FALLBACK: &str = "fallback-looks-like-answer";
const STATES: &str = "state-transition-coverage";
const FIXTURE: &str = "0000000000000000000000000000000000000000";

impl Adapter for CountedCopy {
    fn name(&self) -> &'static str {
        "counted_copy"
    }
    fn reads_reports(&self) -> bool {
        true
    }
    fn run(&self, request: &Request, _room: &Room) -> Result<Evidence, HarnessError> {
        let mut result = Evidence::begin(request, "reports", env!("CARGO_PKG_VERSION"));
        let root = super::project_root(request);
        let fixture = root == Path::new(&request.folder)
            && request.tree.is_empty()
            && request.bases == [FIXTURE];
        let revision = if fixture { FIXTURE } else { &request.tree };
        let mut loaded = std::collections::BTreeMap::new();
        for row in &request.rows {
            let items = request.items.get(row).map_or(&[][..], Vec::as_slice);
            if items.is_empty() {
                result
                    .left_out
                    .push(LeftOut::new(row, LeftOut::WHOLE_ROW, Reason::ToolAbsent));
            }
            for item in items {
                let path = Path::new(item.strip_prefix(REPORT).unwrap_or(item));
                let read = if row == GROWTH {
                    trace::growth::read(path, root, revision, &request.bases, item)
                } else if row == STATES {
                    trace::states::read(path, root, revision, item)
                } else if row == FALLBACK {
                    trace::fallback::read(path, root, revision, item)
                } else {
                    let record = loaded
                        .entry(item)
                        .or_insert_with(|| load(path, root, revision));
                    facts(record, row, item)
                };
                let mut fact = match read {
                    Ok(values) => values,
                    Err(reason) => {
                        result.left_out.push(LeftOut::new(row, item, reason));
                        continue;
                    }
                };
                if row == "open-path-ledger"
                    && let Some(Ok(head)) = loaded.get(item)
                    && let [one] = fact.as_mut_slice()
                {
                    one.base = prior(head, path, root, &request.bases).map(f64::from);
                }
                result
                    .done
                    .entry(row.clone())
                    .or_default()
                    .push(item.clone());
                result.facts.extend(fact);
            }
        }
        for probe in &request.probes {
            let folder = Path::new(&request.folder).join(&probe.folder);
            let report = folder.join("run.counted.json");
            let read = if probe.row == GROWTH {
                trace::growth::read(&report, &folder, FIXTURE, &[FIXTURE.into()], &probe.id)
            } else if probe.row == STATES {
                trace::states::read(&report, &folder, FIXTURE, &probe.id)
            } else if probe.row == FALLBACK {
                trace::fallback::read(&report, &folder, FIXTURE, &probe.id)
            } else {
                facts(&load(&report, &folder, FIXTURE), &probe.row, &probe.id)
            };
            if let Ok(fact) = read {
                result.probe_facts.insert(probe.id.clone(), fact);
            }
        }
        Ok(result)
    }
}

fn load(path: &Path, root: &Path, revision: &str) -> Result<Record, Reason> {
    if revision.is_empty() {
        return Err(Reason::OtherTree);
    }
    let text = text_of(path)?;
    if text.len() > 8 << 20 {
        return Err(Reason::TooLarge);
    }
    Record::read(&text, root, revision)
}

impl Record {
    fn fact(
        &self,
        (row, item): (&str, &str),
        count: u32,
        unit: Option<&str>,
        text: Option<String>,
    ) -> EvidenceFact {
        EvidenceFact {
            row: row.to_owned(),
            item: item.to_owned(),
            path: Some(self.path.clone()),
            line: Some(self.line),
            name: Some(self.function.clone()),
            text,
            value: f64::from(count),
            base: None,
            unit: unit.map(str::to_owned),
            tries: None,
        }
    }
}

impl Record {
    fn partitions(&self, row: &str, item: &str) -> Result<Vec<EvidenceFact>, Reason> {
        let [obs] = self.comparisons.as_deref().map_err(|why| *why)? else {
            return Err(Reason::UnknownForm);
        };
        let blocks = obs.coverage.as_ref().map_err(|why| *why)?;
        Ok(vec![
            self.fact((row, item), blocks.used, Some("used"), blocks.note.clone()),
            self.fact((row, item), blocks.total, Some("blocks"), None),
        ])
    }
    fn decisions(&self, row: &str, item: &str) -> Result<Vec<EvidenceFact>, Reason> {
        let fact = |n, k: &str, note| self.fact((row, item), n, Some(k), note);
        // Only a validated recording can identify an unrelated function.
        let Some(obs) = self.decision.as_ref().map_err(|why| *why)? else {
            return Ok(vec![fact(0, "unsupported", None)]);
        };
        let mut values = vec![fact(obs.terms, "terms", None), fact(obs.line, "line", None)];
        if row == "condition-coverage" {
            values.extend([
                fact(obs.values, "values", None),
                fact(obs.outcomes, "outcomes", None),
                fact(obs.complete, "complete", None),
            ]);
        } else {
            if obs.coupled {
                return Ok(vec![fact(0, "coupled", None)]);
            }
            let missing = if row == "mcdc-unique-cause" {
                &obs.unique
            } else {
                &obs.masking
            };
            let count = u32::try_from(missing.len()).map_err(|_error| Reason::TooLarge)?;
            let note = (!missing.is_empty()).then(|| {
                format!(
                    "Tests did not show an independent effect for {}.",
                    missing.join(", ")
                )
            });
            values.push(fact(count, "missing", note));
        }
        Ok(values)
    }
}

fn facts(
    record: &Result<Record, Reason>,
    row: &str,
    item: &str,
) -> Result<Vec<EvidenceFact>, Reason> {
    let record = record.as_ref().map_err(|why| *why)?;
    let fact = |count, unit: Option<&str>, text| record.fact((row, item), count, unit, text);
    match row {
        "condition-coverage" | "mcdc-unique-cause" | "mcdc-masking" => record.decisions(row, item),
        "open-path-ledger" => {
            let ledger = record.ledger.as_ref().map_err(|why| *why)?;
            Ok(vec![fact(ledger.count, None, Some(ledger.note.clone()))])
        }
        "input-partition-coverage" => record.partitions(row, item),
        "boundary-coverage" | "cell-table" | "branch-distance" => {
            let observations = record.comparisons.as_ref().map_err(|why| *why)?;
            observations
                .iter()
                .map(|obs| {
                    let (number, outcome) = obs.result(row)?;
                    Ok(fact(number, Some(&obs.line.to_string()), outcome))
                })
                .collect()
        }
        "loop-coverage" => {
            let loops = record.loops.as_ref().map_err(|why| *why)?;
            let n = u32::try_from(loops.len()).map_err(|_error| Reason::TooLarge)?;
            let mut items = vec![fact(n, Some("loops"), None)];
            for trips in loops {
                let key = format!("{}-{}", trips.first, trips.last);
                items.push(fact(u32::from(trips.seen), Some(&key), None));
            }
            Ok(items)
        }
        "data-flow-coverage" => {
            let mut items = Vec::new();
            for ((part, whole), (seen, all)) in record.data?.into_iter().zip([
                ("writes", "all-writes"),
                ("pairs", "all-pairs"),
                ("routes", "all-routes"),
            ]) {
                items.push(fact(part, Some(seen), None));
                items.push(fact(whole, Some(all), None));
            }
            Ok(items)
        }
        "prime-path-coverage" => {
            let [(ran, paths), (pairs, possible)] = record.prime?;
            Ok(vec![
                fact(ran, Some("prime"), None),
                fact(paths, Some("paths"), None),
                fact(pairs, Some("pairs"), None),
                fact(possible, Some("possible"), None),
            ])
        }
        "lcsaj-coverage" => {
            let (taken, total) = record.linear?;
            Ok(vec![
                fact(taken, Some("taken"), None),
                fact(total, Some("all"), None),
            ])
        }
        "basis-path-coverage" => {
            let (rank, total) = record.basis?;
            Ok(vec![
                fact(rank, Some("rank"), None),
                fact(total, Some("all"), None),
            ])
        }
        "path-coverage" => {
            let record = record.paths.as_ref().map_err(|why| *why)?;
            let count = u32::try_from(record.total - record.visited.len() as u64)
                .map_err(|_error| Reason::TooLarge)?;
            Ok(vec![fact(count, None, Some(record.summary()))])
        }
        _ => Err(Reason::UnknownForm),
    }
}

impl trace::Segments {
    // Keep consecutive missing numbers together. The work depends on visits,
    // never on the number of paths that did not run.
    fn summary(&self) -> String {
        let seen = self.visited.len() as u64;
        let tenths = seen * 1000 / self.total;
        let percent = if tenths.is_multiple_of(10) {
            (tenths / 10).to_string()
        } else {
            format!("{}.{}", tenths / 10, tenths % 10)
        };
        let mut note = format!("{seen} of {} paths taken ({percent}%)", self.total);
        let mut start = 0;
        let mut ranges = Vec::new();
        for end in self.visited.iter().copied().chain([self.total]) {
            if end > start {
                if ranges.len() == 64 {
                    ranges.push("…".to_owned());
                    break;
                }
                ranges.push(if end == start + 1 {
                    start.to_string()
                } else {
                    format!("{start}–{}", end - 1)
                });
            }
            start = end + 1;
        }
        if !ranges.is_empty() {
            note.push_str(", missing ");
            note.push_str(&ranges.join(", "));
        }
        note
    }
}

fn prior(head: &Record, path: &Path, root: &Path, bases: &[String]) -> Option<u32> {
    let [base] = bases else {
        return None;
    };
    let text = text_of(&super::tool_reports::base_of(path)).ok()?;
    head.previous(&text, root, base).ok()
}
