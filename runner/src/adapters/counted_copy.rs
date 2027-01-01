//! Read recordings from a trusted test step. Never execute a reported command.
#[cfg(test)]
mod tests;
mod trace;

use super::tool_reports::{REPORT, text_of};
use super::{Adapter, Evidence, EvidenceFact, LeftOut, Request, Room};
use crate::engine::answer::Reason;
use crate::exit::HarnessError;
use std::path::Path;
use trace::Record;

pub(super) const ADAPTER: CountedCopy = CountedCopy;
#[derive(Clone, Copy, Debug)]
pub(super) struct CountedCopy;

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
        for row in &request.rows {
            let items = request.items.get(row).map_or(&[][..], Vec::as_slice);
            if items.is_empty() {
                result
                    .left_out
                    .push(LeftOut::new(row, LeftOut::WHOLE_ROW, Reason::ToolAbsent));
            }
            for item in items {
                let path = Path::new(item.strip_prefix(REPORT).unwrap_or(item));
                match read(path, root, revision, row, item) {
                    Ok(fact) => {
                        result
                            .done
                            .entry(row.clone())
                            .or_default()
                            .push(item.clone());
                        result.facts.push(fact);
                    }
                    Err(reason) => result.left_out.push(LeftOut::new(row, item, reason)),
                }
            }
        }
        for probe in &request.probes {
            let folder = Path::new(&request.folder).join(&probe.folder);
            let report = folder.join("run.counted.json");
            if let Ok(fact) = read(&report, &folder, FIXTURE, &probe.row, &probe.id) {
                result.probe_facts.insert(probe.id.clone(), vec![fact]);
            }
        }
        Ok(result)
    }
}

fn read(
    path: &Path,
    root: &Path,
    revision: &str,
    row: &str,
    item: &str,
) -> Result<EvidenceFact, Reason> {
    if revision.is_empty() {
        return Err(Reason::OtherTree);
    }
    let text = text_of(path)?;
    if text.len() > 8 << 20 {
        return Err(Reason::TooLarge);
    }
    let record = Record::read(&text, root, revision)?;
    let count = u32::try_from(record.total - record.visited.len() as u64)
        .map_err(|_error| Reason::TooLarge)?;
    let summary = record.summary();
    Ok(EvidenceFact {
        row: row.to_owned(),
        item: item.to_owned(),
        path: Some(record.path),
        line: Some(record.line),
        name: Some(record.function),
        text: Some(summary),
        value: f64::from(count),
        base: None,
        unit: None,
        tries: None,
    })
}

impl Record {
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
