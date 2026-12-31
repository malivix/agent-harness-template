//! Match query terms, keeping full identifiers and original consumer lines.
use super::{
    Answers, FormatKind, Gap, HashSet, LineRange, Lost, PathClass, Place, Reason, SideSet,
    SourceFile, View, consumer,
};
use std::path::Path;
use std::sync::Arc;

fn query(key: &str) -> bool {
    let key = key.rsplit('.').next().unwrap_or(key);
    matches!(
        key.to_ascii_lowercase().as_str(),
        "expr"
            | "expression"
            | "query"
            | "metric"
            | "metricname"
            | "span"
            | "spanname"
            | "event"
            | "eventname"
            | "filter"
            | "target"
            | "rawsql"
            | "logquery"
            | "selector"
            | "search"
    )
}

impl Lost<'_> {
    fn terms(&self, place: &Place, body: &str, out: &mut Answers<'_>) {
        let mut seen = HashSet::new();
        for token in body.split(|ch: char| !(ch.is_ascii_alphanumeric() || "_.:/-".contains(ch))) {
            let whole = token.trim_matches(['.', ':', '/', '-']);
            let take_parts = !self.names.contains_key(whole);
            let parts = whole.split(['/', ':', '-']).filter(|_| take_parts);
            for word in std::iter::once(whole).chain(parts) {
                let Some(kinds) = self.names.get(word) else {
                    continue;
                };
                if !seen.insert(word) {
                    continue;
                }
                for &kind in kinds {
                    self.report(place.clone(), word, kind, out);
                }
            }
        }
    }

    fn document(
        &self,
        view: &View<'_>,
        file: &SourceFile,
        out: &mut Answers<'_>,
    ) -> Result<(), Reason> {
        let mut bytes = Vec::new();
        view.bytes().read(file, &mut bytes)?;
        view.work().draw(bytes.len() as u64)?;
        let text = std::str::from_utf8(&bytes).map_err(|_encoding| Reason::NotText)?;
        for (line, body) in (1u32..).zip(text.lines()) {
            self.terms(&Place::lines(&file.path, LineRange::one(line)), body, out);
        }
        Ok(())
    }

    pub(super) fn visit(&self, view: &View<'_>, out: &mut Answers<'_>) -> Result<u64, Reason> {
        let mut paths = HashSet::new();
        let formats = view.formats()?;
        for file in &view.sources().files {
            view.work().draw(1)?;
            if !file.side.has(SideSet::HEAD)
                || !file.class.may_get_finding()
                || file.class == PathClass::Test
                || !consumer(&file.path)
            {
                continue;
            }
            if file.look.is_link() {
                out.unknown(super::ROW, Gap::file(&file.path, Reason::Unreadable));
                continue;
            }
            paths.insert(&*file.path);
            if FormatKind::of(&file.path) == Some(FormatKind::Document)
                && let Err(reason) = self.document(view, file, out)
            {
                out.unknown(super::ROW, Gap::file(&file.path, reason));
            }
        }
        for gap in &formats.gaps {
            if paths.contains(&*gap.path) {
                out.unknown(super::ROW, gap.clone());
            }
        }
        let mut examine = |path: &Arc<Path>, line: u32, body: &str| -> Result<(), Reason> {
            view.work().draw(body.len() as u64)?;
            self.terms(&Place::lines(path, LineRange::one(line)), body, out);
            Ok(())
        };
        for file in formats.settings.iter().filter(|f| paths.contains(&*f.path)) {
            for entry in &file.entries {
                view.work().draw(1)?;
                if query(&entry.name) {
                    examine(&file.path, entry.line, entry.value.reveal())?;
                }
            }
        }
        for file in formats.yaml.iter().filter(|f| paths.contains(&*f.path)) {
            for node in &file.nodes {
                view.work().draw(1)?;
                if node.key.as_deref().is_some_and(query)
                    && let Some(value) = &node.value
                {
                    examine(&file.path, node.line, value.reveal())?;
                }
            }
        }
        Ok(paths.len() as u64)
    }
}
