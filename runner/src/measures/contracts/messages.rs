//! Compare each declared reader with the writers whose data it must accept.
use super::{Answers, Contract, ContractKind, Formats, Gap, MeasureId, Reason, SideSet, View};
use crate::config::declared::{Compatibility, Message};
use crate::engine::{
    Work,
    answer::{BaseMatch, Finding, LineRange, Place},
    facts::{FileId, SourceFile},
};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    path::Path,
    sync::Arc,
};

mod json;
mod proto;
mod reports;

pub(super) const ROW: MeasureId = MeasureId("message-schema-compatibility");
type Checked<T> = Result<T, Reason>;

struct Sources<'a> {
    files: HashMap<&'a Path, (FileId, &'a SourceFile)>,
    contracts: BTreeMap<&'a Path, &'a Contract>,
    gaps: BTreeSet<&'a Path>,
    side: SideSet,
}

enum Body<'a> {
    Avro,
    Proto(&'a Contract),
    Json(serde_json::Value),
}

struct Version<'a> {
    body: Body<'a>,
    digest: String,
    size: u64,
}

impl<'a> Sources<'a> {
    fn new(view: &View<'a>, formats: &'a Formats, side: SideSet) -> Checked<Self> {
        view.work().draw(
            (view.sources().files.len() + formats.contracts.len() + formats.gaps.len()) as u64,
        )?;
        Ok(Self {
            files: view.indexed_files(side),
            contracts: formats
                .contracts
                .iter()
                .map(|c| (c.path.as_ref(), c))
                .collect(),
            gaps: formats.gaps.iter().map(|g| g.path.as_ref()).collect(),
            side,
        })
    }
    fn version(&self, view: &View<'_>, out: &mut Answers<'_>, name: &str) -> Checked<Version<'a>> {
        let path = Path::new(name);
        let &(id, file) = self.files.get(path).ok_or(Reason::PartUnread)?;
        if file.hidden {
            return Err(Reason::HiddenByGit);
        }
        let text = view.read_text(file)?;
        let digest = crate::sha256::hex(text.as_bytes());
        let body = match path.extension().and_then(|e| e.to_str()) {
            Some("avsc") => Body::Avro,
            Some("proto") if !self.gaps.contains(path) => {
                let spec = self.contracts.get(path).ok_or(Reason::UnknownForm)?;
                if spec.kind != ContractKind::Protobuf || spec.types.is_empty() {
                    return Err(Reason::UnknownForm);
                }
                let has_enum = spec.types.iter().any(|t| {
                    t.fields
                        .first()
                        .is_some_and(|f| f.written.parse::<i32>().is_ok())
                });
                if has_enum && !crate::formats::proto3(&text)? {
                    return Err(Reason::UnknownForm);
                }
                Body::Proto(spec)
            }
            Some("json") => Body::Json(json::parse(&text)?),
            _ => return Err(Reason::UnknownForm),
        };
        out.inspected(ROW, self.side, id);
        Ok(Version {
            body,
            digest,
            size: text.len() as u64,
        })
    }
}

fn transitive(rule: &Message) -> bool {
    use Compatibility::{BackwardTransitive, ForwardTransitive, FullTransitive};
    rule.stored
        || matches!(
            rule.level,
            BackwardTransitive | ForwardTransitive | FullTransitive
        )
}

struct Check<'a> {
    view: &'a View<'a>,
    reports: reports::Reports<'a>,
    head: Sources<'a>,
    bases: Vec<Sources<'a>>,
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Checked<()> {
    let rules = &view.declared()?.messages;
    if rules.is_empty() {
        return Err(Reason::NothingDeclared);
    }
    let bases = view.base_formats()?;
    if bases.is_empty() {
        return Err(Reason::NoMergeBase);
    }
    let history = view.history()?;
    history.is_whole()?;
    if !history.has_lines() {
        return Err(Reason::PartialClone);
    }
    let sources = bases
        .iter()
        .enumerate()
        .map(|(i, f)| Sources::new(view, f, SideSet::base(i)))
        .collect::<Checked<_>>()?;
    let check = Check {
        view,
        head: Sources::new(view, view.formats()?, SideSet::HEAD)?,
        bases: sources,
        reports: reports::Reports::read(view)?,
    };
    let mut families = BTreeMap::new();
    for rule in rules {
        view.work().draw(1 + rule.retained.len() as u64)?;
        let path: Arc<Path> = Arc::from(Path::new(&rule.path));
        if let Some(known) = families.insert(&rule.name, rule) {
            if known != rule {
                out.unknown(ROW, Gap::file(&path, Reason::UnknownForm));
            }
            continue;
        }
        if let Err(why) = check.family(rule, &path, out) {
            out.unknown(ROW, Gap::file(&path, why));
        }
    }
    Ok(())
}

#[derive(Default)]
struct Assessment {
    failed: Vec<(usize, usize, &'static str)>,
    gap: Option<Reason>,
}

impl Assessment {
    fn record(
        &mut self,
        older: usize,
        newer: usize,
        direction: &'static str,
        result: Checked<bool>,
    ) {
        match result {
            Ok(true) => {}
            Ok(false) => self.failed.push((older, newer, direction)),
            Err(reason) => self.gap = Some(reason),
        }
    }
}

impl<'a> Check<'a> {
    fn history(&self, rule: &Message, out: &mut Answers<'_>) -> Checked<Vec<Version<'a>>> {
        let mut history: Option<Vec<Version<'a>>> = None;
        for base in &self.bases {
            let mut versions = Vec::new();
            if transitive(rule) {
                for file in &rule.retained {
                    versions.push(base.version(self.view, out, file)?);
                }
            }
            versions.push(base.version(self.view, out, &rule.path)?);
            if let Some(first) = &history {
                if first
                    .iter()
                    .zip(&versions)
                    .any(|(a, b)| a.digest != b.digest)
                {
                    return Err(Reason::UnknownForm);
                }
            } else {
                history = Some(versions);
            }
        }
        history.ok_or(Reason::NoMergeBase)
    }

    fn family(&self, rule: &Message, path: &Arc<Path>, out: &mut Answers<'_>) -> Checked<()> {
        let new = self.head.version(self.view, out, &rule.path)?;
        let mut versions = self.history(rule, out)?;
        let last = versions.len();
        let same = versions.last().is_some_and(|old| old.digest == new.digest);
        versions.push(new);
        let result = self.compare(&versions, rule.level)?;
        out.looked(ROW, 1);
        if let Some(reason) = result.gap {
            out.unknown(ROW, Gap::file(path, reason));
        }
        for (older, newer, direction) in result.failed {
            if same && newer == last {
                continue;
            }
            let note = format!(
                "{direction} compatibility fails between versions {} and {}.",
                older + 1,
                newer + 1
            );
            let mut hit = Finding::new(Place::lines(path, LineRange::one(1)), note);
            hit.at_base = vec![BaseMatch::from(newer < last); self.bases.len()];
            out.finding(ROW, hit);
        }
        Ok(())
    }

    fn compare(&self, versions: &[Version<'_>], level: Compatibility) -> Checked<Assessment> {
        use Compatibility::{Backward, BackwardTransitive, Forward, ForwardTransitive};
        let mut result = Assessment::default();
        for (newer, new) in versions.iter().enumerate() {
            for (older, old) in versions[..newer].iter().enumerate() {
                self.view.work().draw(1 + old.size + new.size)?;
                if !matches!(level, Forward | ForwardTransitive) {
                    result.record(older, newer, "Backward", self.accepts(old, new));
                }
                if !matches!(level, Backward | BackwardTransitive) {
                    result.record(older, newer, "Forward", self.accepts(new, old));
                }
            }
        }
        Ok(result)
    }

    fn accepts(&self, writer: &Version<'_>, reader: &Version<'_>) -> Checked<bool> {
        match (&writer.body, &reader.body) {
            (Body::Avro, Body::Avro) => self
                .reports
                .pair("avro-1.12.1", writer, reader)?
                .ok_or(Reason::ToolAbsent),
            (Body::Proto(old), Body::Proto(new)) => proto::accepts(self.view.work(), old, new),
            (Body::Json(old), Body::Json(new)) => {
                if self.reports.pair("jsonschema-4.25.1", writer, reader)? == Some(false) {
                    return Ok(false);
                }
                json::accepts(self.view.work(), old, new)
            }
            _ => Err(Reason::UnknownForm),
        }
    }
}
