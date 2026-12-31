//! Text contrast from a single rule or a declared pair of tokens.
mod color;
mod sheet;

use super::{Answers, MeasureId, Reason, View};
use crate::config::declared::Contrast;
use crate::engine::answer::{Amount, Gap, LineRange, Place, Rests, Sides, Value};
use crate::engine::facts::SideSet;
use crate::formats::{SettingEntry, StyleRule};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;
use std::sync::Arc;

pub(super) const ROW: MeasureId = MeasureId("contrast-ratio");

#[derive(Clone, Copy)]
struct Text {
    large: bool,
    aaa: bool,
}
impl Text {
    fn minimum(self) -> f64 {
        match (self.large, self.aaa) {
            (true, false) => 3.0,
            (false, true) => 7.0,
            _ => 4.5,
        }
    }

    fn describe(self, out: &mut Answers<'_>, place: &Place, ratio: f64) {
        let level = if self.aaa { "AAA" } else { "AA" };
        let size = if self.large { "large" } else { "normal" };
        let minimum = self.minimum();
        out.explain(
            ROW,
            place,
            format!("Contrast {ratio} to 1. {level} for {size} text requires {minimum} to 1."),
        );
        out.minimum(ROW, place, minimum);
    }
}

fn show(out: &mut Answers<'_>, place: Place, colors: Option<(&str, &str)>, text: Option<Text>) {
    let Some(ratio) = colors.and_then(|(ink, paper)| color::ratio(ink, paper)) else {
        out.unresolved_item(ROW, place.gap(Reason::UnknownForm));
        return;
    };
    if let Some(criterion) = text {
        criterion.describe(out, &place, ratio);
    } else {
        out.explain(
            ROW,
            &place,
            format!("Contrast {ratio} to 1 on a separator or line break."),
        );
        out.informational_by_default(ROW, &place);
    }
    out.value(
        ROW,
        place,
        Sides::head(Value::exact(Amount::Number(ratio))),
        Rests::OnPlace,
    );
}

fn declared_json(
    path: &Arc<Path>,
    entries: &[SettingEntry],
    pairs: &[&Contrast],
    out: &mut Answers<'_>,
) {
    let mut keys = HashMap::new();
    for entry in entries {
        keys.entry(entry.name.as_str())
            .and_modify(|item| *item = None)
            .or_insert(Some(entry));
    }
    let get = |name: &str| keys.get(name).copied().flatten();
    for (index, pair) in pairs.iter().enumerate() {
        let ink = get(&pair.foreground);
        let paper = get(&pair.background);
        let line = ink.map_or(1, |e| e.line);
        let place = Place::lines(path, LineRange::one(line)).named(&format!(
            "{} #{}",
            pair.name,
            index + 1
        ));
        let text = Text {
            large: pair.large,
            aaa: pair.aaa,
        };
        show(
            out,
            place,
            ink.zip(paper)
                .map(|(a, b)| (a.value.reveal(), b.value.reveal())),
            Some(text),
        );
    }
}

#[derive(Default)]
struct Input<'a> {
    rules: Vec<&'a StyleRule>,
    pairs: Vec<&'a Contrast>,
    json: Option<&'a [SettingEntry]>,
    gap: Option<Gap>,
    changed: bool,
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let formats = view.formats()?;
    let changed: BTreeSet<_> = view
        .change()?
        .files
        .iter()
        .map(|f| f.path.as_ref())
        .collect();
    let config = changed.contains(Path::new("harness/declared.toml"));
    let mut inputs: BTreeMap<&Path, Input<'_>> = BTreeMap::new();
    if let Some(decl) = view.optional_declarations()? {
        if !Contrast::valid(&decl.contrast) {
            return Err(Reason::UnknownForm);
        }
        for pair in &decl.contrast {
            let path = Path::new(&pair.file);
            if config || changed.contains(path) {
                inputs.entry(path).or_default().pairs.push(pair);
            }
        }
    }
    for path in &changed {
        if path.extension().is_some_and(|s| s == "css") {
            inputs.entry(path).or_default().changed = true;
        }
    }
    if inputs.is_empty() {
        out.looked(ROW, 0);
        return Ok(());
    }
    for rule in &formats.styles {
        if let Some(input) = inputs.get_mut(rule.path.as_ref()) {
            input.rules.push(rule);
        }
    }
    for file in &formats.settings {
        if let Some(input) = inputs.get_mut(file.path.as_ref()) {
            input.json = Some(&file.entries);
        }
    }
    for gap in &formats.gaps {
        if let Some(input) = inputs.get_mut(gap.path.as_ref()) {
            input.gap = Some(gap.clone());
        }
    }
    out.looked(ROW, 0);
    for (id, file) in view.sources().numbered() {
        if !file.side.has(SideSet::HEAD) || !file.class.may_get_finding() {
            continue;
        }
        let Some(input) = inputs.remove(file.path.as_ref()) else {
            continue;
        };
        if let Some(gap) = input.gap {
            out.unknown(ROW, gap);
            continue;
        }
        out.inspected(ROW, SideSet::HEAD, id);
        view.work().draw(1 + file.size)?;
        if let Some(entries) = input.json {
            declared_json(&file.path, entries, &input.pairs, out);
        } else if file.path.extension().is_some_and(|s| s == "css") {
            sheet::measure(view, &file.path, &input, out)?;
        } else {
            out.unknown(ROW, Gap::file(&file.path, Reason::PartUnread));
        }
    }
    for (path, input) in inputs {
        if !input.pairs.is_empty() {
            out.unknown(ROW, Gap::file(&Arc::from(path), Reason::PartUnread));
        }
    }
    Ok(())
}
