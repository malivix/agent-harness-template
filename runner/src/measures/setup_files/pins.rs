//! Compare literal reference occurrences, keeping unresolved references open.
mod docker;
mod yaml;

use super::{Answers, Files, MeasureId, Reason, View};
use crate::engine::answer::{BaseMatch, Finding, Gap, LineRange, Place};
use crate::engine::facts::{FileId, SideSet, SourceFile};
use crate::formats::Formats;
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

pub(super) const ROW: MeasureId = MeasureId("pinned-actions-images");

#[derive(Clone, Copy, Hash, Eq, PartialEq)]
enum Kind {
    Action,
    Image,
}

impl Kind {
    fn pinned(self, text: &str) -> bool {
        let (prefix, len) = match self {
            Self::Action => ("@", 40),
            Self::Image => ("@sha256:", 64),
        };
        text.split_once(prefix).is_some_and(|(name, hash)| {
            !name.is_empty() && hash.len() == len && hash.bytes().all(|b| b.is_ascii_hexdigit())
        })
    }

    fn message(self) -> &'static str {
        match self {
            Self::Action => "Pin this action or reusable workflow to a full commit.",
            Self::Image => "Pin this image to a SHA-256 digest.",
        }
    }
}

#[derive(Default)]
struct References {
    examined: u64,
    open: Vec<Gap>,
    // Never print the source value. Compare exact references only within their file.
    unpinned: Vec<((Kind, String), u32)>,
}
impl References {
    fn unknown(&mut self, path: &Arc<Path>, line: u32) {
        self.open
            .push(Place::lines(path, LineRange::one(line)).gap(Reason::UnknownForm));
    }
    fn check(&mut self, path: &Arc<Path>, line: u32, kind: Kind, text: &str) {
        self.examined += 1;
        if text.is_empty() || text.contains(['$', '{', '}']) || text.contains(char::is_whitespace) {
            self.unknown(path, line);
        } else if !kind.pinned(text) {
            self.unpinned.push(((kind, text.to_owned()), line));
        }
    }
}

struct Inputs<'a> {
    side: SideSet,
    formats: Files<'a>,
    files: HashMap<&'a Path, (FileId, &'a SourceFile)>,
}

impl<'a> Inputs<'a> {
    fn new(view: &View<'a>, formats: &'a Formats, side: SideSet) -> Self {
        let files = view
            .sources()
            .numbered()
            .filter(|(_, f)| f.side.has(side) && f.class.may_get_finding())
            .map(|(id, f)| (f.path.as_ref(), (id, f)))
            .collect();
        Self {
            side,
            formats: Files::new(formats),
            files,
        }
    }

    fn read(
        &self,
        path: &Path,
        view: &View<'_>,
        out: &mut Answers<'_>,
    ) -> Result<References, Reason> {
        let mut refs = References::default();
        let Some(&(id, file)) = self.files.get(path) else {
            return Ok(refs);
        };
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or_default();
        if docker::is_build(name) {
            match view.read_text(file) {
                Ok(text) => docker::scan(&file.path, &text, &mut refs),
                Err(why) => refs.open.push(Gap::file(&file.path, why)),
            }
        } else if yaml::applies(path, name) {
            match self.formats.tree(&file.path) {
                Ok(tree) => {
                    view.work().draw(1 + tree.yaml.nodes.len() as u64)?;
                    yaml::scan(&tree, &mut refs);
                }
                Err(gap) => refs.open.push(gap),
            }
        } else {
            return Ok(refs);
        }
        out.inspected(ROW, self.side, id);
        Ok(refs)
    }
}

#[derive(Default)]
struct Previous {
    counts: HashMap<(Kind, String), usize>,
    gap: Option<Gap>,
}
impl Previous {
    fn from_refs(refs: References) -> Self {
        let mut before = Self {
            gap: refs.open.into_iter().next(),
            ..Self::default()
        };
        for (key, _) in refs.unpinned {
            *before.counts.entry(key).or_default() += 1;
        }
        before
    }

    fn take(&mut self, key: &(Kind, String)) -> BaseMatch {
        if let Some(count) = self.counts.get_mut(key)
            && *count > 0
        {
            *count -= 1;
            BaseMatch::There
        } else {
            self.gap
                .clone()
                .map_or(BaseMatch::NotThere, BaseMatch::NotKnown)
        }
    }
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let bases: Vec<_> = view
        .base_formats()?
        .iter()
        .enumerate()
        .map(|(i, f)| Inputs::new(view, f, SideSet::base(i)))
        .collect();
    let head = Inputs::new(view, view.formats()?, SideSet::HEAD);
    let mut examined = 0;
    for change in &view.change()?.files {
        view.work().draw(1)?;
        let refs = head.read(&change.path, view, out)?;
        examined += refs.examined;
        for gap in refs.open {
            out.unknown(ROW, gap);
        }
        if refs.unpinned.is_empty() {
            continue;
        }
        let mut before = Vec::new();
        for (i, base) in bases.iter().enumerate() {
            // The change list records renames relative to the first base only.
            let old = change
                .old_path
                .as_ref()
                .filter(|_| i == 0)
                .unwrap_or(&change.path);
            before.push(Previous::from_refs(base.read(old, view, out)?));
        }
        for (key, line) in refs.unpinned {
            view.work().draw(1 + bases.len() as u64)?;
            let place = Place::lines(&change.path, LineRange::one(line));
            let mut finding = Finding::new(place, key.0.message());
            finding.at_base = before.iter_mut().map(|base| base.take(&key)).collect();
            out.finding(ROW, finding);
        }
    }
    out.looked(ROW, examined);
    Ok(())
}
