//! Shared reading of revision-bound reports. One inventory must be complete
//! on its own. Independent results can be supplied in separate files.
use super::tool_reports::REPORT;
use super::{Evidence, EvidenceFact, LeftOut, Request, project_root};
use crate::engine::answer::Reason;
use std::path::{Component, Path};

pub(super) const FIXTURE: &str = "0000000000000000000000000000000000000000";

pub(super) fn revision(request: &Request) -> &str {
    if project_root(request) == Path::new(&request.folder)
        && request.tree.is_empty()
        && request.bases == [FIXTURE]
    {
        FIXTURE
    } else {
        &request.tree
    }
}

#[derive(Clone, Copy)]
pub(super) enum Layout {
    Inventory,
    Separate,
}

type Reader = fn(&str, &Path, &str, &str, &[String]) -> Result<Vec<EvidenceFact>, Reason>;

pub(super) fn collect(
    request: &Request,
    layout: Layout,
    read: Reader,
    example: fn(&str) -> &'static str,
) -> Evidence {
    let mut answer = Evidence::begin(request, "reports", env!("CARGO_PKG_VERSION"));
    let tree = revision(request);
    for row in &request.rows {
        let items = request.items.get(row).map_or(&[][..], Vec::as_slice);
        let missing = match layout {
            Layout::Inventory if items.len() != 1 => Some(Reason::NotReported),
            Layout::Separate if items.is_empty() => Some(Reason::ToolAbsent),
            Layout::Inventory | Layout::Separate => None,
        };
        if let Some(reason) = missing {
            answer
                .left_out
                .push(LeftOut::new(row, LeftOut::WHOLE_ROW, reason));
            continue;
        }
        for item in items {
            let path = Path::new(item.strip_prefix(REPORT).unwrap_or(item));
            match read(row, path, item, tree, &request.bases) {
                Ok(facts) => {
                    answer
                        .done
                        .entry(row.clone())
                        .or_default()
                        .push(item.clone());
                    answer.facts.extend(facts);
                }
                Err(reason) => answer.left_out.push(LeftOut::new(row, item, reason)),
            }
        }
    }
    for probe in &request.probes {
        let path = Path::new(&request.folder)
            .join(&probe.folder)
            .join(example(&probe.row));
        if let Ok(facts) = read(&probe.row, &path, &probe.id, FIXTURE, &[FIXTURE.into()]) {
            answer.probe_facts.insert(probe.id.clone(), facts);
        }
    }
    answer
}

pub(super) fn label(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
}
pub(super) fn valid_target(name: &str, path: &str) -> bool {
    label(name)
        && !path.is_empty()
        && !path.chars().any(char::is_control)
        && Path::new(path)
            .components()
            .all(|c| matches!(c, Component::Normal(_)))
}

pub(super) fn source(path: &str, name: &str, lang: &str) -> bool {
    let ext = Path::new(path).extension().and_then(|s| s.to_str());
    path.len() <= 4096
        && valid_target(name, path)
        && matches!(
            (lang, ext),
            ("go", Some("go"))
                | ("python", Some("py"))
                | ("rust", Some("rs"))
                | ("typescript", Some("ts" | "tsx"))
        )
}

pub(super) fn comparison<'a, T>(
    bases: &'a [String],
    runs: &'a [T],
) -> Result<(&'a str, &'a T), Reason> {
    match (bases, runs) {
        ([base], [run]) => Ok((base, run)),
        _ => Err(Reason::NoBaseReport),
    }
}
