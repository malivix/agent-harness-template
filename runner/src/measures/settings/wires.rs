//! New readers missing a writer and new writers missing a reader.
mod files;
mod reader;

use super::{Answers, FileText, MeasureId, NAME, Notes, Project, Reason, View, keys};
use crate::config::declared::{Declared, PartnerKind as Kind, PartnerSide as Side};
use crate::engine::answer::{BaseMatch, Finding, Gap, LineRange, Place};
use crate::engine::facts::SideSet;
use crate::measures::shape::functions;
use std::collections::{BTreeMap, BTreeSet};

pub(super) const ROW: MeasureId = MeasureId("half-wired-names");
const START: u16 = 64;
const QUERY: u16 = 100;
const KEY_BYTES: usize = 256;
const COMMAND: u16 = 101;

pub(in crate::measures) fn note_surface(
    file: &FileText<'_>,
    notes: &mut Notes<'_>,
) -> Result<(), Reason> {
    keys::note(file, notes)?;
    reader::read::<true>(file, notes)
}

pub(in crate::measures) fn surface_kind(
    n: &crate::engine::facts::Note,
    name: &str,
) -> Option<&'static str> {
    match n.kind {
        COMMAND => Some("command"),
        QUERY => Some("query"),
        _ if keys::is_site(n)
            && !keys::config(n)
            && matches!(name, "USERPROFILE" | "RUNNER_TEMP") =>
        {
            None
        }
        _ if keys::is_site(n) => Some("setting"),
        _ => {
            let tag = n.kind.checked_sub(START)?;
            let kind = Kind::ALL.get(usize::from(tag / 2))?;
            (*kind == Kind::Setting || (matches!(kind, Kind::Route | Kind::Table) && tag % 2 == 1))
                .then(|| kind.word())
        }
    }
}

pub(in crate::measures) fn inline_sql(
    view: &View<'_>,
    file: &crate::engine::facts::SourceFile,
    source: &mut Option<String>,
    n: &crate::engine::facts::Note,
) -> Result<crate::formats::Formats, Reason> {
    use crate::formats::{FormatFile, Formats};
    use std::{path::Path, sync::Arc};
    if n.kind != QUERY || n.value == 0 {
        return Err(Reason::UnknownForm);
    }
    if source.is_none() {
        *source = Some(view.read_text(file)?);
    }
    let code = source.as_deref().ok_or(Reason::PartUnread)?;
    let start = usize::try_from(n.value >> 32).map_err(|_size| Reason::PartUnread)?;
    let len = usize::try_from(n.value & i64::from(u32::MAX)).map_err(|_size| Reason::PartUnread)?;
    let sql = code.get(start..start + len).ok_or(Reason::PartUnread)?;
    let path = Arc::from(Path::new("inline.sql"));
    let mut parsed = Formats::default();
    parsed.read(
        &FormatFile {
            path: &path,
            text: sql,
        },
        view.work(),
    );
    Ok(parsed)
}

pub(super) fn note(file: &FileText<'_>, notes: &mut Notes<'_>) -> Result<(), Reason> {
    reader::read::<false>(file, notes)
}

fn identifier(key: &str) -> bool {
    !key.is_empty()
        && key.len() <= KEY_BYTES
        && key
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_.:/-".contains(&c))
}

#[derive(Default)]
struct Pair {
    read: Option<Place>,
    write: Option<Place>,
}

impl Pair {
    fn lone(&self) -> Option<(Side, &Place)> {
        match (&self.read, &self.write) {
            (None, Some(at)) => Some((Side::Write, at)),
            (Some(at), None) => Some((Side::Read, at)),
            _ => None,
        }
    }
}

#[derive(Default)]
struct Names {
    pairs: BTreeMap<(Kind, String), Pair>,
    gaps: BTreeMap<(Kind, Side), Gap>,
    examined: u64,
}

fn other(side: Side) -> Side {
    match side {
        Side::Read => Side::Write,
        Side::Write => Side::Read,
    }
}

impl Names {
    fn add(&mut self, kind: Kind, side: Side, key: Option<&str>, place: Place) {
        self.examined += 1;
        let Some(key) = key.filter(|s| identifier(s)) else {
            self.gaps
                .entry((kind, side))
                .or_insert_with(|| place.gap(Reason::UnknownForm));
            return;
        };
        let pair = self.pairs.entry((kind, key.to_owned())).or_default();
        let dest = match side {
            Side::Read => &mut pair.read,
            Side::Write => &mut pair.write,
        };
        if dest.as_ref().is_none_or(|old| place < *old) {
            *dest = Some(place);
        }
    }
    fn collect(
        view: &View<'_>,
        project: &Project,
        side: SideSet,
        declared: Option<&Declared>,
        out: &mut Answers<'_>,
    ) -> Result<Self, Reason> {
        let mut names = Self::default();
        super::inputs::each_product(view, project, |record, file| {
            names.record(view, project, record, file)
        })?;
        names.files(view, side, declared, out)?;
        Ok(names)
    }
    fn record(
        &mut self,
        view: &View<'_>,
        project: &Project,
        record: &crate::engine::facts::FileRecord,
        file: &crate::engine::facts::SourceFile,
    ) -> Result<(), Reason> {
        let at = |line| Place::lines(&file.path, LineRange::one(line));
        for site in keys::sites(record) {
            self.add(
                Kind::Setting,
                Side::Read,
                site.name.map(|id| project.name(id)),
                at(site.line),
            );
        }
        let mut source = None;
        for n in record.notes_of(NAME) {
            if n.kind == QUERY {
                if n.value == 0 {
                    self.incomplete_sql(&at(n.line));
                    continue;
                }
                let parsed = inline_sql(view, file, &mut source, n)?;
                self.embedded(&parsed, &at(n.line));
            } else if let Some(tag) = n.kind.checked_sub(START)
                && let Some(&kind) = Kind::ALL.get(usize::from(tag / 2))
            {
                let role = if tag % 2 == 0 {
                    Side::Read
                } else {
                    Side::Write
                };
                self.add(kind, role, n.name.map(|id| project.name(id)), at(n.line));
            }
        }
        Ok(())
    }
    fn prior(&self, key: &(Kind, String), side: Side) -> BaseMatch {
        if self
            .pairs
            .get(key)
            .and_then(Pair::lone)
            .is_some_and(|(role, _)| role == side)
        {
            if let Some(gap) = self.gaps.get(&(key.0, other(side))) {
                return BaseMatch::NotKnown(gap.clone());
            }
            BaseMatch::There
        } else if let Some(gap) = self.gaps.get(&(key.0, side)) {
            BaseMatch::NotKnown(gap.clone())
        } else {
            BaseMatch::NotThere
        }
    }
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let bases = functions::bases(view)?;
    let declared = view.base_declared()?;
    if declared.len() != bases.len() {
        return Err(Reason::NoMergeBase);
    }
    let mut peers = declared
        .iter()
        .map(|base| base.partners.iter().collect::<BTreeSet<_>>());
    let mut accepted = peers.next().unwrap_or_default();
    for set in peers {
        accepted.retain(|p| set.contains(p));
    }
    let external: BTreeSet<_> = accepted
        .into_iter()
        .map(|p| (p.kind, p.name.as_str(), p.side))
        .collect();
    let head = Names::collect(
        view,
        view.head(),
        SideSet::HEAD,
        view.optional_declarations()?,
        out,
    )?;
    let mut previous = Vec::new();
    for (i, (base, rules)) in bases.iter().zip(declared).enumerate() {
        previous.push(Names::collect(
            view,
            base,
            SideSet::base(i),
            Some(rules),
            out,
        )?);
    }
    out.looked(ROW, head.examined);
    for gap in head.gaps.values() {
        out.unknown(ROW, gap.clone());
    }
    let complete = super::complete(view, bases);
    for (key, pair) in &head.pairs {
        let Some((role, at)) = pair.lone() else {
            continue;
        };
        let (kind, name) = key;
        let needed = other(role);
        if external.contains(&(*kind, name.as_str(), needed))
            || head.gaps.contains_key(&(*kind, needed))
        {
            continue;
        }
        if !complete {
            out.unknown(ROW, at.gap(Reason::PartUnread));
            continue;
        }
        let missing = match needed {
            Side::Read => "reader",
            Side::Write => "writer",
        };
        let mut hit = Finding::new(
            at.clone(),
            format!(
                "No {missing} found for the {} `{name}`. Check its other end or declare an outside partner.",
                kind.word()
            ),
        );
        hit.at_base = previous.iter().map(|old| old.prior(key, role)).collect();
        out.finding(ROW, hit);
    }
    if complete {
        out.weighed(ROW);
    }
    Ok(())
}
