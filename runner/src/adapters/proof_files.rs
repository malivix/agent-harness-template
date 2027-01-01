//! A trusted proof step writes one inventory for the checked revision.
//! The measure joins it to the declarations and source digests read by the runner.
use serde::Deserialize;
use std::path::Path;

use super::tool_reports::{REPORT, text_of};
use super::{Adapter, Evidence, EvidenceFact, LeftOut, Request, Room};
use crate::engine::answer::Reason;
use crate::exit::HarnessError;

pub(super) const ADAPTER: ProofFiles = ProofFiles;
const ROW: &str = "honest-proof";
const FIXTURE: &str = "0000000000000000000000000000000000000000";

#[derive(Clone, Copy, Debug)]
pub(super) struct ProofFiles;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Inventory {
    format: u32,
    tree: String,
    tool: String,
    version: String,
    complete: bool,
    proofs: Vec<Proof>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Proof {
    path: String,
    line: u32,
    name: String,
    state: State,
    source: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum State {
    Passed,
    Failed,
    Ignored,
}

impl Adapter for ProofFiles {
    fn name(&self) -> &'static str {
        "proof_files"
    }

    fn reads_reports(&self) -> bool {
        true
    }

    fn run(&self, request: &Request, _room: &Room) -> Result<Evidence, HarnessError> {
        let mut answer = Evidence::begin(request, "reports", env!("CARGO_PKG_VERSION"));
        let fixture = super::project_root(request) == Path::new(&request.folder)
            && request.tree.is_empty()
            && request.bases == [FIXTURE];
        let tree = if fixture { FIXTURE } else { &request.tree };
        for row in &request.rows {
            let items = request.items.get(row).map_or(&[][..], Vec::as_slice);
            let [item] = items else {
                answer
                    .left_out
                    .push(LeftOut::new(row, LeftOut::WHOLE_ROW, Reason::NotReported));
                continue;
            };
            let path = Path::new(item.strip_prefix(REPORT).unwrap_or(item));
            match read(row, path, item, tree) {
                Ok(facts) => {
                    answer.done.insert(row.clone(), items.to_vec());
                    answer.facts.extend(facts);
                }
                Err(reason) => answer.left_out.push(LeftOut::new(row, item, reason)),
            }
        }
        for probe in &request.probes {
            let path = Path::new(&request.folder)
                .join(&probe.folder)
                .join("run.proofs.json");
            if let Ok(facts) = read(&probe.row, &path, &probe.id, FIXTURE) {
                answer.probe_facts.insert(probe.id.clone(), facts);
            }
        }
        Ok(answer)
    }
}

fn read(row: &str, path: &Path, item: &str, tree: &str) -> Result<Vec<EvidenceFact>, Reason> {
    if row != ROW {
        return Err(Reason::UnknownForm);
    }
    let text = text_of(path)?;
    if text.len() > 8 << 20 {
        return Err(Reason::TooLarge);
    }
    parse(&text, item, tree)
}

fn parse(text: &str, item: &str, tree: &str) -> Result<Vec<EvidenceFact>, Reason> {
    let report: Inventory = serde_json::from_str(text).map_err(|_error| Reason::UnknownForm)?;
    if report.format != 1 || report.tool != "kani" || report.version.trim().is_empty() {
        return Err(Reason::UnknownForm);
    }
    if tree.is_empty() || report.tree != tree {
        return Err(Reason::OtherTree);
    }
    if !report.complete || report.proofs.is_empty() {
        return Err(Reason::ReportCut);
    }
    let mut facts = Vec::new();
    for proof in report.proofs {
        if proof.line == 0
            || proof.name.is_empty()
            || proof.path.is_empty()
            || proof.source.len() != 64
            || !proof.source.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Err(Reason::UnknownForm);
        }
        facts.push(EvidenceFact {
            row: ROW.into(),
            item: item.into(),
            path: Some(proof.path),
            line: Some(proof.line),
            value: f64::from(u8::from(!matches!(proof.state, State::Ignored))),
            unit: Some(proof.source),
            name: Some(proof.name),
            text: None,
            tries: None,
            base: None,
        });
    }
    Ok(facts)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_a_finished_inventory_for_the_requested_revision_counts() {
        let report = serde_json::json!({"format":1,"tool":"kani","version":"0.69.0",
            "tree":FIXTURE,"complete":true,"proofs":[{"path":"src/lib.rs","line":2,
            "name":"check","source":"a".repeat(64),"state":"failed"}]});
        assert_eq!(
            parse(&report.to_string(), "proofs", FIXTURE).unwrap().len(),
            1
        );
        assert_eq!(
            parse(&report.to_string(), "proofs", "other").unwrap_err(),
            Reason::OtherTree
        );
        for (pointer, value) in [
            ("/complete", false.into()),
            ("/proofs", serde_json::json!([])),
            ("/proofs/0/line", 0.into()),
            ("/proofs/0/state", "pending".into()),
            ("/proofs/0/source", "none".into()),
            ("/tool", "unknown".into()),
            ("/version", "".into()),
            ("/format", 2.into()),
        ] {
            let mut bad = report.clone();
            *bad.pointer_mut(pointer).unwrap() = value;
            assert!(
                parse(&bad.to_string(), "proofs", FIXTURE).is_err(),
                "{pointer}"
            );
        }
    }
}
