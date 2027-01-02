//! Evidence for the four sections of the ML Test Score checklist.
//! The project attests to the method. Never run or display its evidence.
use super::{Answers, ML, Reason, View};
use crate::config::declared::MlCheck;
use crate::engine::answer::{Amount, BaseValue, Bound, Place, Rests, Sides, Value};
use crate::engine::facts::SideSet;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

const SECTIONS: [&str; 4] = ["data", "model", "infra", "monitor"];
const ITEMS: usize = 7;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Answer {
    Automatic,
    Manual,
    No,
    Excluded,
    #[default]
    Missing,
}

impl Answer {
    fn label(self) -> &'static str {
        match self {
            Self::Automatic => "automatic",
            Self::Manual => "manual",
            Self::No => "no",
            Self::Excluded => "not applicable",
            Self::Missing => "missing",
        }
    }
}

#[derive(Default)]
struct Section([Answer; ITEMS]);

impl Section {
    fn value(&self) -> Value {
        let mut points = 0.0;
        let mut bound = Bound::Exact;
        for answer in self.0 {
            match answer {
                Answer::Automatic => points += 1.0,
                Answer::Manual => points += 0.5,
                Answer::No | Answer::Excluded => {}
                Answer::Missing => bound = Bound::AtLeast,
            }
        }
        Value {
            amount: Amount::Number(points),
            bound,
        }
    }

    fn against(&self, older: &Self) -> BaseValue {
        if self.0.contains(&Answer::Missing)
            || older.0.contains(&Answer::Missing)
            || self.0.iter().all(|&a| a == Answer::Excluded)
            || self
                .0
                .iter()
                .zip(older.0)
                .any(|(&a, b)| (a == Answer::Excluded) != (b == Answer::Excluded))
        {
            return BaseValue::Unknown(Reason::PartUnread);
        }
        BaseValue::same(older.value())
    }

    fn describe(&self, name: &str) -> String {
        self.0
            .iter()
            .enumerate()
            .map(|(i, a)| format!("{name}-{} {}", i + 1, a.label()))
            .collect::<Vec<_>>()
            .join(", ")
    }
}

type Checklist = [Section; 4];

fn read(view: &View<'_>, side: SideSet, items: &[MlCheck]) -> Result<Checklist, Reason> {
    if items.len() > SECTIONS.len() * ITEMS {
        return Err(Reason::UnknownForm);
    }
    view.work().draw(view.sources().files.len() as u64)?;
    let files = view.indexed_files(side);
    let mut list = Checklist::default();
    let mut seen = [[false; ITEMS]; 4];
    let mut documents = BTreeMap::new();
    for item in items {
        view.work().draw(
            1 + (item.item.len() + item.answer.len() + item.file.len() + item.sha256.len()) as u64,
        )?;
        let (name, id) = item.item.split_once('-').ok_or(Reason::UnknownForm)?;
        let section = SECTIONS
            .iter()
            .position(|&s| s == name)
            .ok_or(Reason::UnknownForm)?;
        let [digit @ b'1'..=b'7'] = id.as_bytes() else {
            return Err(Reason::UnknownForm);
        };
        let index = usize::from(*digit - b'1');
        if std::mem::replace(&mut seen[section][index], true) {
            return Err(Reason::UnknownForm);
        }
        documents
            .entry(item.file.as_str())
            .or_insert_with(Vec::new)
            .push((section, index, item));
    }
    // Read each document once and release it before opening the next one.
    for (name, checks) in documents {
        let Some((_, file)) = files.get(Path::new(name)) else {
            continue;
        };
        if file.hidden || file.path.to_str() != Some(name) || name == "harness/declared.toml" {
            continue;
        }
        let Ok(text) = view.read_text(file) else {
            continue;
        };
        let hash = crate::sha256::hex(text.as_bytes());
        view.work().draw(text.len() as u64)?;
        let wanted: BTreeSet<_> = checks.iter().map(|(_, _, item)| item.line).collect();
        let present: BTreeSet<_> = (1_u32..)
            .zip(text.lines())
            .filter_map(|(n, line)| (wanted.contains(&n) && !line.trim().is_empty()).then_some(n))
            .collect();
        for (section, index, item) in checks {
            if hash != item.sha256 || !present.contains(&item.line) {
                continue;
            }
            list[section].0[index] = match item.answer.as_str() {
                "auto" => Answer::Automatic,
                "manual" => Answer::Manual,
                "no" => Answer::No,
                "na" => Answer::Excluded,
                _ => Answer::Missing,
            };
        }
    }
    Ok(list)
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let items = &view.declared()?.ml_checks;
    if items.is_empty() {
        return Err(Reason::NothingDeclared);
    }
    let now = read(view, SideSet::HEAD, items)?;
    let mut bases = Vec::new();
    for (i, d) in view.base_declared()?.iter().enumerate() {
        let old = if d.ml_checks.is_empty() {
            Ok(None)
        } else {
            read(view, SideSet::base(i), &d.ml_checks).map(Some)
        };
        bases.push(old);
    }
    out.looked(ML, items.len() as u64);
    for (i, section) in now.iter().enumerate() {
        let name = SECTIONS[i];
        let place = Place::project().named(name);
        let mut sides = Sides::head(section.value());
        for older in &bases {
            sides.bases.push(match older {
                Ok(Some(before)) => section.against(&before[i]),
                Ok(None) => BaseValue::Absent,
                Err(reason) => BaseValue::Unknown(*reason),
            });
        }
        out.explain(ML, &place, section.describe(name));
        out.value(ML, place, sides, Rests::OnPlace);
    }
    Ok(())
}
