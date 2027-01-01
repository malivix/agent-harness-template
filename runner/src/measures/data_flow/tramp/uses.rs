//! Bind the single read of a parameter to the argument that contains it.
use super::{Edge, Param};
use crate::engine::answer::Reason;
use crate::engine::facts::{
    CallForm, FileRecord, FileText, Link, NameId, ParameterKind, RowRef, SourceLanguage, TokenKind,
};
use crate::engine::{DefUse, Notes, Project, Work};
use crate::measures::UnitName;
use std::collections::HashMap;

const ARG: u16 = 1;

// Save the position within the kept function before the file tokens go away.
// Index by argument row, not line. Nested calls may share both line and name.
pub(in crate::measures::data_flow) fn read(
    file: &FileText<'_>,
    notes: &mut Notes<'_>,
) -> Result<(), Reason> {
    for call in &file.tree.calls {
        let Some(row) = call.function else { continue };
        let start = file.tree.functions[row as usize].span.first;
        for i in call.arguments.numbers() {
            let span = file.tree.arguments[i as usize].value;
            let start_text = file.tokens.text(span.first, file.text);
            if (file.language == SourceLanguage::Python && matches!(start_text, b"*" | b"**"))
                || (matches!(
                    file.language,
                    SourceLanguage::TypeScript
                        | SourceLanguage::Script
                        | SourceLanguage::JavaScript
                ) && start_text == b"...")
            {
                notes.add(ARG, i, None, -1)?;
            } else if span.first == span.last
                && (file.tokens.kind[span.first as usize] == TokenKind::Name
                    || (file.language == SourceLanguage::Rust && start_text == b"self"))
                && let Some(local) = span.first.checked_sub(start)
            {
                let expanded = file.language == SourceLanguage::Go
                    && file.tokens.text(span.first + 1, file.text) == b"...";
                notes.add(ARG, i, None, if expanded { -1 } else { i64::from(local) })?;
            }
        }
    }
    Ok(())
}

#[derive(Default)]
pub(in crate::measures::data_flow) struct Targets {
    pub(super) kept: std::collections::HashSet<RowRef>,
    positions: HashMap<(RowRef, u32), Param>,
    names: HashMap<(RowRef, NameId), Param>,
}

impl Targets {
    pub(in crate::measures::data_flow) fn new(
        project: &Project,
        work: &Work,
    ) -> Result<Self, Reason> {
        let mut this = Self {
            kept: project.kept(work)?.iter().map(|f| f.row).collect(),
            ..Self::default()
        };
        for r in project.records() {
            work.draw(1 + (r.functions.len() + r.parameters.len()) as u64)?;
            this.index(r);
        }
        Ok(this)
    }

    fn index(&mut self, r: &FileRecord) {
        for (row, f) in (0u32..).zip(&r.functions) {
            let item = RowRef {
                file: r.file,
                row: f.item,
            };
            let params = f.parameters.of(&r.parameters);
            if params.iter().any(|p| p.kind == ParameterKind::Receiver) {
                continue;
            }
            for (i, p) in (0u32..).zip(params) {
                if p.kind == ParameterKind::Rest {
                    break;
                }
                if let Some(name) = p.name {
                    let key = Param {
                        owner: RowRef { file: r.file, row },
                        name,
                    };
                    self.positions.insert((item, i), key);
                    self.names.insert((item, name), key);
                }
            }
        }
    }
    fn destination(&self, link: Link, position: u32, keyword: Option<NameId>) -> Edge {
        match link {
            Link::Certain(item) => {
                let found = match keyword {
                    Some(name) => self.names.get(&(item, name)),
                    None => self.positions.get(&(item, position)),
                };
                found.copied().map(Some).ok_or(Reason::UnclearLink)
            }
            Link::Outside(_) => Ok(None),
            Link::Local | Link::Missing | Link::Doubtful { .. } => Err(Reason::UnclearLink),
        }
    }

    pub(in crate::measures::data_flow) fn arguments(
        &self,
        project: &Project,
        r: &FileRecord,
        work: &Work,
    ) -> Result<HashMap<(u32, u32), Edge>, Reason> {
        let links = project.links(work)?;
        work.draw((r.notes.len() + r.calls.len() + r.arguments.len()) as u64)?;
        let tokens: HashMap<_, _> = r
            .notes_of(UnitName("data_flow"))
            .iter()
            .filter(|n| n.kind == ARG)
            .map(|n| (n.line, n.value))
            .collect();
        let mut by_read = HashMap::new();
        for (row, call) in (0u32..).zip(&r.calls) {
            let Some(owner) = call.function else { continue };
            let link = links.target(RowRef { file: r.file, row });
            let mut plain = call.form == CallForm::Whole;
            for (position, index) in (0u32..).zip(call.arguments.numbers()) {
                let arg = r.arguments[index as usize];
                let Some(&token) = tokens.get(&index) else {
                    continue;
                };
                let Ok(token) = u32::try_from(token) else {
                    plain = false;
                    continue;
                };
                let target = if plain {
                    self.destination(link, position, arg.name)
                } else {
                    Err(Reason::UnclearLink)
                };
                by_read.insert((owner.row(), token), target);
            }
        }
        Ok(by_read)
    }
}

pub(super) fn edges(
    uses: &DefUse,
    row: u32,
    arguments: &HashMap<(u32, u32), Edge>,
    work: &Work,
) -> Result<HashMap<NameId, Edge>, Reason> {
    work.draw((uses.definitions.len() + uses.reads.len()) as u64)?;
    let mut params = HashMap::new();
    for d in &uses.definitions {
        if d.is_parameter {
            params.insert(d.variable, (d.name, None));
        } else if let Some((_, state)) = params.get_mut(&d.variable) {
            *state = Some(Ok(None));
        }
    }
    for read in &uses.reads {
        if let Some((_, state)) = params.get_mut(&read.variable) {
            let edge = if state.is_some() {
                Ok(None)
            } else if read.is_captured {
                Err(Reason::UnknownForm)
            } else {
                arguments
                    .get(&(row, read.token))
                    .copied()
                    .unwrap_or(Ok(None))
            };
            *state = Some(edge);
        }
    }
    Ok(params
        .into_values()
        .map(|(name, state)| (name, state.unwrap_or(Ok(None))))
        .collect())
}
