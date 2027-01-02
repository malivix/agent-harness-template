//! A training decision made before the test rows were set aside can bias evaluation.
mod flow;
mod notebook;

use super::{Answers, FileText, MeasureId, Reason, View};
use crate::engine::answer::{BaseMatch, Finding, Gap, LineRange, Place};
use crate::engine::facts::{FileId, PathClass, SideSet, SourceFile, SourceLanguage, Tokens, Tree};
use crate::engine::{Fuel, Limits, Project, tokens, tree};
use crate::measures::changed;
use notebook::Script;
use std::collections::HashMap;
use std::{path::Path, sync::Arc};

pub(super) const ROW: MeasureId = MeasureId("test-data-leakage");
const PY: SourceLanguage = SourceLanguage::Python;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Key {
    path: Arc<Path>,
    owner: Arc<str>,
    method: String,
    receiver: String,
    sample: String,
}
#[derive(Default)]
struct Scan {
    found: Vec<(Key, Place)>,
    gaps: Vec<Gap>,
    examined: u64,
}

impl Scan {
    fn side(
        view: &View<'_>,
        project: &Project,
        side: SideSet,
        out: &mut Answers<'_>,
    ) -> Result<Self, Reason> {
        let mut scan = Self::default();
        for (id, file) in view.sources().numbered() {
            view.work().draw(1)?;
            if !file.side.has(side)
                || file.class != PathClass::Product
                || !changed::is_changed(file)
                || (file.language != Some(PY)
                    && file.path.extension().is_none_or(|ext| ext != "ipynb"))
            {
                continue;
            }
            match scan.read(view, project, id, file) {
                Ok(()) if file.language.is_none() => out.inspected(ROW, side, id),
                Ok(()) => {}
                Err(why) => scan.gaps.push(Gap::file(&file.path, why)),
            }
        }
        Ok(scan)
    }
    fn read(
        &mut self,
        view: &View<'_>,
        project: &Project,
        id: FileId,
        file: &SourceFile,
    ) -> Result<(), Reason> {
        if file.hidden {
            return Err(Reason::HiddenByGit);
        }
        if file.size > Limits::FILE_BYTES as u64 {
            return Err(Reason::TooLarge);
        }
        let raw = view.read_text(file)?;
        let script = if file.language == Some(PY) {
            Script::plain(raw)
        } else {
            Script::notebook(&raw)?
        };
        let text = script.text.as_bytes();
        let mut words = Tokens::default();
        let mut syntax = Tree::default();
        let mut lexer = Fuel::for_text(text.len());
        tokens(PY, text, &mut lexer, &mut words)?;
        let mut reader = Fuel::for_tree(words.len());
        tree(PY, text, &words, &mut reader, &mut syntax)?;
        view.work()
            .draw(lexer.spent() + reader.spent() + words.len() as u64)?;
        if !syntax.gaps.is_empty() || !words.gaps.is_empty() {
            return Err(Reason::PartUnread);
        }
        let file_text = FileText {
            id,
            file,
            language: PY,
            text,
            tokens: &words,
            tree: &syntax,
        };
        flow::inspect(self, &file_text, &script, project, view.work())
    }
    fn add(&mut self, key: Key, script: &Script, line: u32) {
        let place = if let Some(cell) = script.cells.get((line - 1) as usize) {
            Place {
                path: Some(Arc::clone(&key.path)),
                ..Place::default()
            }
            .named(&format!("{} in cell {cell}", key.method))
        } else {
            Place::lines(&key.path, LineRange::one(line)).named(&key.method)
        };
        self.found.push((key, place));
    }
}

struct Before {
    hits: changed::Pool<Key>,
    gaps: HashMap<Arc<Path>, Gap>,
}
impl Before {
    fn new(scan: Scan, moves: &HashMap<&Path, &Arc<Path>>) -> Self {
        let rename = |p: &Arc<Path>| {
            moves
                .get(p.as_ref())
                .map_or_else(|| Arc::clone(p), |new| Arc::clone(new))
        };
        let mut hits = changed::Pool::new();
        for (mut key, _) in scan.found {
            key.path = rename(&key.path);
            hits.add(key);
        }
        let gaps = scan
            .gaps
            .into_iter()
            .map(|g| (rename(&g.path), g))
            .collect();
        Self { hits, gaps }
    }
    fn compare(&mut self, key: &Key) -> BaseMatch {
        crate::measures::calls::at_base(self.hits.take(key), self.gaps.get(&key.path))
    }
}

fn samples(view: &View<'_>, out: &mut Answers<'_>) -> Result<bool, Reason> {
    use crate::measures::tool_reports;
    if let Some(report) = view.optional_evidence("data_rows")?
        && let Some(missing) = report.left_out_of(ROW.0).next()
    {
        out.unknown(ROW, Gap::whole(missing.reason()));
        return Ok(false);
    }
    let completed = tool_reports::completed(view, "data_rows", ROW.0)?;
    let [fact] = completed.as_slice() else {
        return Ok(false);
    };
    let (name, place) = tool_reports::named_place(fact)?;
    let ([training, testing, shared], prior): ([u32; 3], Vec<u32>) =
        serde_json::from_str(tool_reports::payload(view, fact)?)
            .map_err(|_error| Reason::UnknownForm)?;
    if prior.len() != tool_reports::expected_bases(view) {
        return Err(Reason::NoBaseReport);
    }
    out.looked(ROW, 1);
    out.completed_test(
        ROW,
        name,
        std::collections::BTreeMap::from([
            ("training", training as usize),
            ("testing", testing as usize),
            ("shared", shared as usize),
        ]),
    );
    if shared > 0 {
        let mut hit = Finding::new(
            place,
            format!(
                "The training and test exports share {shared} distinct rows. Keep each complete record on one side of the split."
            ),
        );
        hit.at_base = prior.iter().map(|&n| BaseMatch::from(n > 0)).collect();
        out.finding(ROW, hit);
    }
    Ok(true)
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let now = Scan::side(view, view.head(), SideSet::HEAD, out)?;
    out.looked(ROW, now.examined);
    for gap in now.gaps {
        out.unknown(ROW, gap);
    }
    if !samples(view, out)? && now.examined > 0 {
        // Code cannot establish whether the two samples contain repeated rows.
        out.unknown(ROW, Gap::whole(Reason::NoSamples));
    }
    let moves = changed::moves(view.sources()).collect();
    let mut previous = Vec::new();
    for (i, base) in super::bases(view, out, ROW).iter().enumerate() {
        let old = Scan::side(view, base, SideSet::base(i), out)?;
        previous.push(Before::new(old, &moves));
    }
    for (key, place) in now.found {
        let mut hit = Finding::new(
            place,
            "This step uses data before the train and test split. Fit on the training rows alone to keep evaluation independent.",
        );
        hit.at_base
            .extend(previous.iter_mut().map(|base| base.compare(&key)));
        out.finding(ROW, hit);
    }
    if view.all_files_available() {
        out.weighed(ROW);
    }
    Ok(())
}
