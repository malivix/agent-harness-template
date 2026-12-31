//! Literal test responses, matched against local interface descriptions only.
use super::{Answers, Contract, Formats, Gap, MeasureId, Reason, SideSet, View, documents};
use crate::engine::{
    Fuel,
    answer::{BaseMatch, Finding, LineRange, Place},
    facts::{PathClass, SourceLanguage, Tokens},
    tokens,
};
use serde_json::Value;
use std::{collections::BTreeMap, path::Path, sync::Arc};

mod library;
mod literal;
mod schema;

pub(super) const ROW: MeasureId = MeasureId("stale-fakes");

struct Example {
    line: u32,
    method: String,
    url: String,
    status: u16,
    body: Value,
}

struct Mismatch {
    path: Arc<Path>,
    line: u32,
    key: String,
    what: &'static str,
}

#[derive(Default)]
struct Scan {
    found: Vec<Mismatch>,
    open: Option<Gap>,
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let change = view.change()?;
    view.work().draw(change.files.len() as u64)?;
    let moves: BTreeMap<_, _> = change
        .files
        .iter()
        .filter_map(|file| Some((file.path.as_ref(), file.old_path.as_deref()?)))
        .collect();
    let mut previous = Vec::new();
    for (i, input) in view.base_formats()?.iter().enumerate() {
        let mut counts = BTreeMap::new();
        let scan = collect(view, out, input, SideSet::base(i))?;
        for m in scan.found {
            *counts.entry((m.path, m.key)).or_insert(0usize) += 1;
        }
        previous.push((counts, scan.open));
    }
    let mut names = BTreeMap::new();
    for m in collect(view, out, view.formats()?, SideSet::HEAD)?.found {
        let path = moves.get(m.path.as_ref()).copied().unwrap_or(&m.path);
        let number = names
            .entry((Arc::clone(&m.path), m.key.clone()))
            .or_insert(0usize);
        *number += 1;
        let place = Place::lines(&m.path, LineRange::one(m.line))
            .named(&format!("test-reply-{}-{number}", &m.key[..16]));
        let mut hit = Finding::new(place, m.what);
        for (known, gap) in &mut previous {
            let count = known.get_mut(&(Arc::from(path), m.key.clone()));
            let old = count.is_some_and(|n| {
                let present = *n > 0;
                *n = n.saturating_sub(1);
                present
            });
            hit.at_base.push(match (old, gap.as_ref()) {
                (false, Some(g)) => BaseMatch::NotKnown(g.clone()),
                _ => BaseMatch::from(old),
            });
        }
        out.finding(ROW, hit);
    }
    Ok(())
}

fn collect(
    view: &View<'_>,
    out: &mut Answers<'_>,
    input: &Formats,
    side: SideSet,
) -> Result<Scan, Reason> {
    let specs = documents(view, out, ROW, input, side)?;
    let mut scratch = Tokens::default();
    let mut scan = Scan::default();
    for (id, file) in view.sources().numbered() {
        let Some(lang) = file.language.filter(|l| supported(*l)) else {
            continue;
        };
        if !file.side.has(side) || file.class != PathClass::Test {
            continue;
        }
        out.inspected(ROW, side, id);
        let result = if file.hidden {
            Err(Reason::HiddenByGit)
        } else {
            view.read_text(file)
        };
        let inspect = || -> Result<(), Reason> {
            let text = result?;
            let bytes = text.as_bytes();
            tokens(lang, bytes, &mut Fuel::for_text(bytes.len()), &mut scratch)?;
            let src = literal::Source {
                language: lang,
                tokens: &scratch,
                text: bytes,
                work: view.work(),
            };
            let mut gap = !scratch.gaps.is_empty();
            let mut scope = library::Scope::default();
            for (at, _) in (0u32..).zip(&scratch.kind) {
                let example = match src.example(at, &mut scope) {
                    Ok(Some(e)) => e,
                    Ok(None) => continue,
                    Err(Reason::UnknownForm) => {
                        gap = true;
                        continue;
                    }
                    Err(reason) => return Err(reason),
                };
                if side == SideSet::HEAD {
                    out.looked(ROW, 1);
                }
                match schema::check(&specs, &example, view.work()) {
                    Ok(Some(what)) => {
                        scan.found.push(Mismatch {
                            path: Arc::clone(&file.path),
                            line: example.line,
                            key: example.key(what),
                            what,
                        });
                    }
                    Ok(None) => {}
                    Err(Reason::UnknownForm) => gap = true,
                    Err(reason) => return Err(reason),
                }
            }
            if gap {
                Err(Reason::UnknownForm)
            } else {
                Ok(())
            }
        };
        if let Err(reason) = inspect() {
            let gap = Gap::file(&file.path, reason);
            if side == SideSet::HEAD {
                out.unknown(ROW, gap);
            } else {
                scan.open.get_or_insert_with(|| gap.clone());
                out.unknown_before(ROW, gap);
            }
        }
    }
    Ok(scan)
}

impl Example {
    fn key(&self, what: &str) -> String {
        let data = serde_json::json!([self.method, self.url, self.status, self.body, what]);
        crate::sha256::hex(data.to_string().as_bytes())
    }
}

fn supported(language: SourceLanguage) -> bool {
    matches!(
        language,
        SourceLanguage::Python
            | SourceLanguage::TypeScript
            | SourceLanguage::Script
            | SourceLanguage::Go
    )
}
