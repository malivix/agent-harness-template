//! Package denominators. A missing population has no fraction.
use crate::engine::answer::{Amount, Reason, Value};
use crate::engine::facts::{FileRecord, NameId, SourceLanguage, Tokens, TypeForm};
use crate::engine::{Fuel, Project, tokens};
use crate::measures::{View, types};
use std::collections::HashSet;

#[derive(Clone, Copy)]
pub(super) enum Metric {
    Instability,
    Abstractness,
    Distance,
}
impl Metric {
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Instability => "instability",
            Self::Abstractness => "abstractness",
            Self::Distance => "distance",
        }
    }
}
#[derive(Default, Clone, Copy)]
pub(super) struct Counts {
    degree: u32,
    outgoing: u32,
    types: u32,
    abstract_types: u32,
}
impl Counts {
    pub(super) fn enters(&mut self) -> Result<(), Reason> {
        self.degree = self.degree.checked_add(1).ok_or(Reason::TooLarge)?;
        Ok(())
    }
    pub(super) fn leaves(&mut self) -> Result<(), Reason> {
        self.enters()?;
        self.outgoing += 1;
        Ok(())
    }
    pub(super) fn more_stable_than(self, other: Self) -> bool {
        u64::from(self.outgoing) * u64::from(other.degree)
            < u64::from(other.outgoing) * u64::from(self.degree)
    }
    pub(super) fn ratio(self) -> Amount {
        Amount::Share {
            part: u64::from(self.outgoing),
            whole: u64::from(self.degree),
        }
    }
    pub(super) fn value(self, metric: Metric) -> Option<Value> {
        let amount = match metric {
            Metric::Instability if self.degree != 0 => self.ratio(),
            Metric::Abstractness if self.types != 0 => Amount::Share {
                part: u64::from(self.abstract_types),
                whole: u64::from(self.types),
            },
            Metric::Distance if self.degree != 0 && self.types != 0 => {
                let a = f64::from(self.abstract_types) / f64::from(self.types);
                let incoming = f64::from(self.degree - self.outgoing) / f64::from(self.degree);
                Amount::Number((a - incoming).abs())
            }
            Metric::Instability | Metric::Abstractness | Metric::Distance => return None,
        };
        Some(Value::exact(amount))
    }

    pub(super) fn add_types(
        &mut self,
        project: &Project,
        file: &FileRecord,
        view: &View<'_>,
    ) -> Result<(), Reason> {
        view.work()
            .draw(1 + (file.types.len() + file.bases.len()) as u64)?;
        let classes = abstract_classes(project, file, view)?;
        for ty in &file.types {
            if matches!(ty.form, TypeForm::Extension | TypeForm::Alias) {
                continue;
            }
            let item = file.items.get(ty.item as usize).ok_or(Reason::PartUnread)?;
            if item.is_local {
                continue;
            }
            self.types = self.types.checked_add(1).ok_or(Reason::TooLarge)?;
            if types::interface(project, file, ty)
                || classes.contains(&(item.lines.first, item.name))
            {
                self.abstract_types += 1;
            }
        }
        Ok(())
    }
}

// TypeScript stores a class signature starting at 'class', after the
// abstract modifier. Verify the preceding token on the actual source side.
fn abstract_classes(
    project: &Project,
    file: &FileRecord,
    view: &View<'_>,
) -> Result<HashSet<(u32, NameId)>, Reason> {
    let mut classes = HashSet::new();
    if file.language != SourceLanguage::TypeScript
        || !file.types.iter().any(|ty| ty.form == TypeForm::Record)
    {
        return Ok(classes);
    }
    let source = project
        .sources()
        .file(file.file)
        .ok_or(Reason::PartUnread)?;
    let text = view.read_text(source)?;
    if !text.contains("abstract") {
        return Ok(classes);
    }
    let bytes = text.as_bytes();
    let mut list = Tokens::default();
    let mut fuel = Fuel::for_text(bytes.len());
    tokens(file.language, bytes, &mut fuel, &mut list)?;
    view.work().draw(fuel.spent() + list.len() as u64)?;
    if !list.gaps.is_empty() {
        return Err(Reason::PartUnread);
    }
    for (i, &byte) in (0u32..).zip(&list.start).skip(1) {
        if list.text(i, bytes) == b"class" && list.text(i - 1, bytes) == b"abstract" {
            let name = std::str::from_utf8(list.text(i + 1, bytes))
                .map_err(|_encoding| Reason::NotText)?;
            if let Some(id) = project.names().find(name) {
                classes.insert((list.line_of(byte), id));
            }
        }
    }
    Ok(classes)
}
