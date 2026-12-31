//! A document can lose its destination even when none of its lines changed.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

use crate::checks::links;
use crate::engine::answer::{Finding, LineRange, Place, Reason};
use crate::engine::facts::SideSet;
use crate::formats::Formats;
use crate::measures::changed::{Pool, moves};
use crate::measures::{Answers, MeasureId, View};

pub(super) const ROW: MeasureId = MeasureId("dead-document-references");

/// Compare destinations in the same document. Each old occurrence pays for one new one.
type Key = (Arc<Path>, String);

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let renamed: HashMap<_, _> = moves(view.sources()).collect();
    let mut old = Vec::new();
    // A missing base leaves the head visible. The view records the reason for judge.
    for (index, formats) in view.base_formats().unwrap_or_default().iter().enumerate() {
        let mut pool = Pool::new();
        visit(
            view,
            SideSet::base(index),
            formats,
            |(path, target), _, _| {
                let path = if index == 0 {
                    renamed.get(&*path).map_or(path, |new| Arc::clone(new))
                } else {
                    path
                };
                pool.add((path, target));
            },
        )?;
        old.push(pool);
    }
    let examined = visit(view, SideSet::HEAD, view.formats()?, |key, line, part| {
        let place = Place::lines(&key.0, LineRange::one(line));
        let text = format!("the link target `{part}` does not exist");
        let mut finding = Finding::new(place, text);
        finding.at_base = old.iter_mut().map(|pool| pool.take(&key)).collect();
        out.finding(ROW, finding);
    })?;
    out.looked(ROW, examined);
    Ok(())
}

/// All paths, including generated files, can be destinations. Only own documents get findings.
fn visit(
    view: &View<'_>,
    side: SideSet,
    formats: &Formats,
    mut missing: impl FnMut(Key, u32, &str),
) -> Result<u64, Reason> {
    let mut paths = HashSet::new();
    let mut own = HashSet::new();
    for file in &view.sources().files {
        view.work().draw(1)?;
        if file.side.has(side) {
            if file.class.may_get_finding() {
                own.insert(&*file.path);
            }
            for path in file.path.ancestors() {
                view.work().draw(1)?;
                if !paths.insert(path) {
                    break;
                }
            }
        }
    }
    let mut examined = 0;
    for doc in &formats.documents {
        view.work().draw(1)?;
        if !own.contains(&*doc.path) {
            continue;
        }
        examined += 1;
        for link in &doc.links {
            view.work().draw(1)?;
            let Some(part) = local(&link.target) else {
                continue;
            };
            let target = links::resolve(&doc.path, part);
            if target
                .as_ref()
                .is_some_and(|path| paths.contains(Path::new(path)))
            {
                continue;
            }
            let key = (
                Arc::clone(&doc.path),
                target.unwrap_or_else(|| part.to_owned()),
            );
            missing(key, link.line, part);
        }
    }
    Ok(examined)
}

/// Ignore URLs, same-page anchors and templates. Never carry query values into a finding.
fn local(target: &str) -> Option<&str> {
    let part = target.split(['?', '#']).next()?;
    let scheme = part.split('/').next()?.contains(':');
    let template = part.contains(['<', '{']) && part.contains(['>', '}']);
    (!part.is_empty() && !scheme && !template && !part.starts_with("//")).then_some(part)
}
