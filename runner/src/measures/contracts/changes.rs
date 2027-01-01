//! Compare the documented declarations on both sides of the change.
use super::{Answers, Contract, ContractKind, Formats, Gap, MeasureId, Reason, SideSet, View};
use crate::engine::{
    Work,
    answer::{BaseMatch, Finding, LineRange, Place},
    facts::SourceFile,
};
use crate::formats::{ContractField, ContractOperation, ContractType};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::Path;
use std::sync::Arc;

mod api;
mod named;
pub(super) mod scalar;

pub(super) const ROW: MeasureId = MeasureId("breaking-contract");
type ResultOf<T> = Result<T, Reason>;

#[derive(Debug, PartialOrd, Ord, PartialEq, Eq)]
struct Hit {
    line: u32,
    why: &'static str,
    owner: Arc<str>,
    subject: String,
}

impl Hit {
    /// Keep a review attached to its declaration as lines move. Never show raw names.
    fn finding(&self, view: &View<'_>, path: &Arc<Path>) -> ResultOf<Finding> {
        view.work()
            .draw((self.owner.len() + self.subject.len()) as u64)?;
        let id = crate::sha256::hex(format!("{}\0{}", self.owner, self.subject).as_bytes());
        let place =
            Place::lines(path, LineRange::one(self.line)).named(&format!("contract-{}", &id[..16]));
        Ok(Finding::new(place, self.why))
    }
}

#[derive(Default)]
struct Comparison {
    hits: BTreeSet<Hit>,
    owner: Arc<str>,
    open: Option<Reason>,
}

impl Comparison {
    fn note(&mut self, subject: &str, line: u32, why: &'static str) {
        self.hits.insert(Hit {
            line,
            why,
            owner: Arc::clone(&self.owner),
            subject: subject.to_owned(),
        });
    }
}

struct Version<'a> {
    spec: &'a Contract,
    source: &'a SourceFile,
}

struct Index<'a> {
    specs: BTreeMap<&'a Path, Version<'a>>,
    unread: HashSet<&'a Path>,
}

fn index<'a>(
    view: &View<'a>,
    out: &mut Answers<'_>,
    formats: &'a Formats,
    side: SideSet,
) -> ResultOf<Index<'a>> {
    view.work()
        .draw((formats.contracts.len() + formats.gaps.len() + view.sources().files.len()) as u64)?;
    let mut files = view.indexed_files(side);
    let mut unread: HashSet<_> = formats.gaps.iter().map(|g| g.path.as_ref()).collect();
    let mut specs = BTreeMap::new();
    for spec in &formats.contracts {
        if spec.kind == ContractKind::JsonSchema {
            continue;
        }
        let Some((id, source)) = files.remove(spec.path.as_ref()) else {
            continue;
        };
        if source.hidden || unread.contains(spec.path.as_ref()) {
            unread.insert(spec.path.as_ref());
            if side == SideSet::HEAD {
                out.unknown(ROW, Gap::file(&spec.path, Reason::PartUnread));
            }
            continue;
        }
        out.inspected(ROW, side, id);
        specs.insert(spec.path.as_ref(), Version { spec, source });
    }
    for gap in &formats.gaps {
        if files.contains_key(gap.path.as_ref()) && contract_name(&gap.path) {
            if side == SideSet::HEAD {
                out.unknown(ROW, gap.clone());
            } else {
                out.unknown_before(ROW, gap.clone());
            }
        }
    }
    unread.extend(files.into_keys());
    Ok(Index { specs, unread })
}

fn contract_name(path: &Path) -> bool {
    matches!(
        path.extension().and_then(|e| e.to_str()),
        Some("proto" | "gql" | "graphql")
    ) || path
        .file_stem()
        .and_then(|s| s.to_str())
        .is_some_and(|s| s.starts_with("openapi") || s.starts_with("swagger"))
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> ResultOf<()> {
    let bases = view.base_formats()?;
    let confirmations = sites(view)?;
    if bases.is_empty() {
        return Err(Reason::NoMergeBase);
    }
    let head = index(view, out, view.formats()?, SideSet::HEAD)?;
    let moves = moved(view, &head)?;
    let mut earlier = Vec::new();
    let old_paths: HashSet<_> = moves.values().copied().collect();
    for (n, base) in bases.iter().enumerate() {
        let old = index(view, out, base, SideSet::base(n))?;
        for (path, before) in &old.specs {
            if !head.specs.contains_key(path) && !old_paths.contains(path) {
                out.unknown(ROW, Gap::file(&before.spec.path, Reason::PartUnread));
            }
        }
        earlier.push(old);
    }
    for (&path, after) in &head.specs {
        let prior = moves.get(path).copied().unwrap_or(path);
        if prior != path && bases.len() != 1 {
            out.unknown(ROW, Gap::file(&after.spec.path, Reason::UnknownForm));
            continue;
        }
        let mut common: Option<BTreeSet<Hit>> = None;
        let mut problem = None;
        for old in &earlier {
            let mut diff = Comparison::default();
            if old.unread.contains(prior) {
                problem = Some(Reason::PartUnread);
                break;
            }
            if let Some(before) = old.specs.get(prior) {
                if before.spec.kind != after.spec.kind {
                    problem = Some(Reason::UnknownForm);
                    break;
                }
                let result = compare(view, before, after, &mut diff);
                if let Err(reason) = result {
                    problem = Some(reason);
                    break;
                }
                if let Some(reason) = diff.open {
                    out.unknown(ROW, Gap::file(&after.spec.path, reason));
                }
            }
            if let Some(first) = &mut common {
                if *first != diff.hits {
                    out.unknown(ROW, Gap::file(&after.spec.path, Reason::UnknownForm));
                }
                first.retain(|hit| diff.hits.contains(hit));
            } else {
                common = Some(diff.hits);
            }
        }
        if let Some(why) = problem {
            out.unknown(ROW, Gap::file(&after.spec.path, why));
            continue;
        }
        out.looked(ROW, 1);
        for hit in common.unwrap_or_default() {
            let mut finding = hit.finding(view, &after.spec.path)?;
            if after.spec.kind == ContractKind::Protobuf
                && confirmations.contains(&(path, hit.line, hit.subject.as_str()))
            {
                finding.also_reported_by = Some("buf");
            }
            finding.at_base = vec![BaseMatch::NotThere; bases.len()];
            out.finding(ROW, finding);
        }
    }
    Ok(())
}

fn moved<'a>(view: &View<'a>, head: &Index<'_>) -> ResultOf<BTreeMap<&'a Path, &'a Path>> {
    let change = view.change()?;
    view.work().draw(change.files.len() as u64)?;
    Ok(change
        .files
        .iter()
        .filter(|f| head.specs.contains_key(f.path.as_ref()))
        .filter_map(|f| Some((f.path.as_ref(), f.old_path.as_deref()?)))
        .collect())
}

fn compare(
    view: &View<'_>,
    before: &Version<'_>,
    after: &Version<'_>,
    diff: &mut Comparison,
) -> ResultOf<()> {
    match after.spec.kind {
        ContractKind::OpenApi => api::compare(view.work(), before.spec, after.spec, diff),
        ContractKind::GraphQl => named::graphql(view, before, after, diff),
        ContractKind::Protobuf => named::protobuf(view, before, after, diff),
        ContractKind::JsonSchema => Err(Reason::UnknownForm),
    }
}

fn sites<'a>(view: &View<'a>) -> ResultOf<BTreeSet<(&'a Path, u32, &'a str)>> {
    use crate::measures::tool_reports::{completed, whole_number};
    let mut sites = BTreeSet::new();
    for fact in completed(view, "tool_reports", "type-and-lint-findings")? {
        if let (Some(name), Some(path), Some(line)) =
            (fact.name.as_deref(), fact.path.as_deref(), fact.line)
            && name.starts_with("buf:")
            && whole_number(fact.value) == Some(1)
            && fact.unit.is_none()
        {
            sites.insert((Path::new(path), line, name));
        }
    }
    Ok(sites)
}

fn unique<'a, T: 'a>(
    items: &'a [T],
    name: impl Fn(&T) -> &str,
) -> ResultOf<BTreeMap<&'a str, &'a T>> {
    let mut index = BTreeMap::new();
    for item in items {
        if index.insert(name(item), item).is_some() {
            return Err(Reason::UnknownForm);
        }
    }
    Ok(index)
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Direction {
    Input,
    Output,
}

impl Direction {
    fn breaks(self, order: std::cmp::Ordering) -> bool {
        match self {
            Self::Input => order.is_lt(),
            Self::Output => order.is_gt(),
        }
    }
}
