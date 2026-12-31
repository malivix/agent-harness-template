//! References still in use after the last known producer disappears.
mod emit;
mod queries;
use super::{Answers, FileText, MeasureId, NAME, Notes, Reason, View};
use crate::engine::answer::{BaseMatch, Finding, Gap, LineRange, Place};
use crate::engine::facts::{PathClass, SideSet, SourceFile};
use crate::engine::{Project, Work};
use crate::formats::FormatKind;
use crate::measures::shape::functions;
pub(super) use emit::note;
use std::collections::{HashMap, HashSet};
use std::path::Path;

pub(super) const ROW: MeasureId = MeasureId("broken-watch");
const METRIC: u16 = 1;
const SPAN: u16 = 2;
const EVENT: u16 = 3;

#[derive(Default)]
struct Emissions<'a> {
    names: HashSet<(u16, &'a str)>,
    open: HashSet<u16>,
    order: Vec<(u16, &'a str)>,
}
fn emissions<'a>(project: &'a Project, work: &Work) -> Result<Emissions<'a>, Reason> {
    let mut seen = Emissions::default();
    for record in project.records() {
        let notes = record.notes_of(NAME);
        work.draw(notes.len() as u64 + 1)?;
        for note in notes
            .iter()
            .filter(|n| matches!(n.kind, METRIC | SPAN | EVENT))
        {
            if let Some(name) = note.name {
                let pair = (note.kind, project.name(name));
                if seen.names.insert(pair) {
                    seen.order.push(pair);
                }
            } else {
                seen.open.insert(note.kind);
            }
        }
    }
    Ok(seen)
}

fn consumer(path: &Path) -> bool {
    let name = path.to_string_lossy().to_ascii_lowercase();
    match FormatKind::of(path) {
        Some(FormatKind::Document) => name.contains("runbook") || name.contains("playbook"),
        Some(FormatKind::Yaml | FormatKind::Setting) => [
            "alert",
            "dashboard",
            "grafana",
            "prometheus",
            "monitor",
            "rules",
        ]
        .iter()
        .any(|marker| name.contains(marker)),
        _ => false,
    }
}

struct Lost<'a> {
    current: Emissions<'a>,
    previous: Vec<Emissions<'a>>,
    names: HashMap<&'a str, Vec<u16>>,
}

impl<'a> Lost<'a> {
    fn collect(view: &'a View<'_>) -> Result<Self, Reason> {
        let current = emissions(view.head(), view.work())?;
        let mut previous = Vec::new();
        let mut names: HashMap<_, Vec<_>> = HashMap::new();
        for base in functions::bases(view)? {
            let old = emissions(base, view.work())?;
            for &(kind, name) in &old.order {
                if current.names.contains(&(kind, name)) {
                    continue;
                }
                let types = names.entry(name).or_default();
                if !types.contains(&kind) {
                    types.push(kind);
                }
            }
            previous.push(old);
        }
        Ok(Self {
            current,
            previous,
            names,
        })
    }
    fn report(&self, place: Place, word: &str, kind: u16, out: &mut Answers<'_>) {
        if self.current.open.contains(&kind) {
            out.unknown(ROW, place.gap(Reason::UnclearLink));
            return;
        }
        let family = match kind {
            METRIC => "metric",
            SPAN => "span",
            _ => "log event",
        };
        let mut finding = Finding::new(
            place,
            format!(
                "This reference still uses {family} \x60{word}\x60. The code no longer emits it."
            ),
        );
        for base in &self.previous {
            let prior = if base.names.contains(&(kind, word)) {
                BaseMatch::NotThere
            } else if base.open.contains(&kind) {
                BaseMatch::NotKnown(finding.place.clone().gap(Reason::UnclearLink))
            } else {
                BaseMatch::There
            };
            finding.at_base.push(prior);
        }
        out.finding(ROW, finding);
    }
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let lost = Lost::collect(view)?;
    let seen = lost.visit(view, out)?;
    // Inspect removed producers even when the last consumer was retired too.
    out.looked(ROW, seen + lost.names.len() as u64);
    let whole = |p: &Project| p.records().iter().all(|r| r.gaps.is_empty());
    if view.all_files_available() && whole(view.head()) && view.bases()?.iter().all(whole) {
        out.weighed(ROW);
    }
    Ok(())
}
