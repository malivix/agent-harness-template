//! Keep parameter locations and simple defaults while the declaration is available.
use super::{FileText, NameId, Notes, Reason, Target, Work};
use crate::engine::facts::{Argument, ParameterKind, TokenKind, ValueForm};
use crate::measures::{cases::syntax, marks::code::Code};
use std::collections::HashMap;

const PARAMETER: u16 = 50;
pub(super) const CALLBACK: u16 = 51;
pub(super) const WRAPPED: u16 = 52;

pub(super) fn read(file: &FileText<'_>, notes: &mut Notes<'_>) -> Result<(), Reason> {
    let code = Code::new(file);
    syntax::choices(&code, notes)?;
    for param in &file.tree.parameters {
        let start = param.name.unwrap_or(0);
        let at = param.written.map_or(start, |span| span.last) + 1;
        let written = code.text(at) == "=";
        let literal = written
            && matches!(code.text(at + 2), "," | ")" | "/")
            && (matches!(code.kind(at + 1), TokenKind::Number | TokenKind::Text)
                || matches!(
                    code.text(at + 1),
                    "true" | "false" | "True" | "False" | "None" | "null"
                ));
        notes.add(
            PARAMETER,
            code.line(start),
            literal.then(|| code.text(at + 1)),
            i64::from(written),
        )?;
    }
    for (index, argument) in (0..).zip(&file.tree.arguments) {
        let at = argument.value.first;
        if at == argument.value.last && code.is_name(at) && !code.is_test(at) {
            notes.add(CALLBACK, code.line(at), Some(code.text(at)), 0)?;
        }
        if file.language == crate::engine::facts::SourceLanguage::Rust
            && argument.value.last == at + 3
            && code.text(at) == "Some"
            && code.text(at + 1) == "("
            && matches!(code.text(at + 2), "true" | "false")
        {
            notes.add(WRAPPED, code.line(at), Some(code.text(at + 2)), index)?;
        }
    }
    for at in 1..code.len() {
        if code.is_name(at)
            && matches!(code.text(at - 1), "=" | ":=" | "return")
            && (matches!(code.text(at + 1), ";" | "}")
                || matches!(code.kind(at + 1), TokenKind::LineEnd | TokenKind::End))
            && !code.is_test(at)
        {
            notes.add(CALLBACK, code.line(at), Some(code.text(at)), 0)?;
        }
    }
    Ok(())
}

pub(super) struct Parameters {
    pub lines: Vec<u32>,
    defaults: Vec<Option<Argument>>,
    positions: HashMap<NameId, usize>,
}

impl Parameters {
    pub(super) fn of(target: &Target<'_>) -> Result<Self, Reason> {
        let notes = target.notes;
        let start = notes.partition_point(|n| n.kind < PARAMETER);
        let mut lines = Vec::new();
        let mut positions = HashMap::new();
        let mut defaults = Vec::new();
        let params = target.function.parameters;
        for (i, p) in params.of(&target.record.parameters).iter().enumerate() {
            let note = notes
                .get(start + params.start as usize + i)
                .filter(|n| n.kind == PARAMETER)
                .ok_or(Reason::PartUnread)?;
            let name = p.name.ok_or(Reason::UnknownForm)?;
            positions.insert(name, i);
            lines.push(note.line);
            let default = if p.kind == ParameterKind::Optional {
                Some(Argument {
                    name: None,
                    form: if note.value == 0 {
                        ValueForm::Other
                    } else {
                        ValueForm::Literal
                    },
                    value: note.name,
                })
            } else {
                None
            };
            defaults.push(default);
        }
        Ok(Self {
            lines,
            defaults,
            positions,
        })
    }

    pub(super) fn bind(
        &self,
        arguments: &[Argument],
        work: &Work,
    ) -> Result<Vec<Option<Argument>>, Reason> {
        work.draw((arguments.len() + self.lines.len()) as u64)?;
        let mut values = vec![None; self.lines.len()];
        for (i, arg) in arguments.iter().enumerate() {
            let at = match arg.name {
                Some(name) => *self.positions.get(&name).ok_or(Reason::UnclearLink)?,
                None => i,
            };
            let slot = values.get_mut(at).ok_or(Reason::UnknownForm)?;
            if slot.replace(*arg).is_some() {
                return Err(Reason::UnknownForm);
            }
        }
        if values
            .iter()
            .zip(&self.defaults)
            .any(|(given, default)| given.is_none() && default.is_none())
        {
            return Err(Reason::UnknownForm);
        }
        Ok(values)
    }
    pub(super) fn default(&self, index: usize) -> Option<Argument> {
        self.defaults[index]
    }
}
