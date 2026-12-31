//! Card and Glass complexity of a function and its distinct project callees.
use super::complexity::{Index, Score};
use super::{
    FileText, FunctionFlags, HashSet, Link, MeasureId, NAME, Notes, Project, Reason, RowRef, Work,
};
use crate::engine::facts::{Node, NodeKind, ParameterKind, TokenKind};
use crate::measures::marks::code::Code;

pub(super) const ROW: MeasureId = MeasureId("card-glass");
const HAS_OUTPUT: u16 = 53;

/// Each function has at most one result channel. Ignore returns from nested functions.
pub(super) fn note(file: &FileText<'_>, notes: &mut Notes<'_>) -> Result<(), Reason> {
    let nodes = &file.tree.nodes;
    let code = Code::new(file);
    for (row, f) in (0..).zip(&file.tree.functions) {
        let start = f.node.0 as usize;
        let end = start + 1 + nodes[start].size as usize;
        let mut i = start + 1;
        while i < end {
            let node = nodes[i];
            if matches!(node.kind, NodeKind::Closure | NodeKind::Function) {
                i += node.size as usize + 1;
                continue;
            }
            let next = node.token + 1;
            let expression = i == start + 1 && node.kind == NodeKind::Condition;
            if expression
                || (node.kind == NodeKind::Return
                    && !node.has(Node::ON_ERROR)
                    && !matches!(
                        code.kind(next),
                        TokenKind::LineEnd | TokenKind::End | TokenKind::Dedent
                    )
                    && !matches!(code.text(next), ";" | "}"))
            {
                notes.add(HAS_OUTPUT, row, None, 1)?;
                break;
            }
            i += 1;
        }
    }
    Ok(())
}

pub(super) struct Glass {
    outputs: HashSet<RowRef>,
}

impl Glass {
    pub(super) fn returns(&self, project: &Project, at: RowRef, own: &super::Function) -> bool {
        own.result.map_or_else(
            || self.outputs.contains(&at),
            |name| {
                !matches!(
                    project.name(name),
                    "void" | "None" | "()" | "( )" | "never" | "!"
                )
            },
        )
    }
}
impl Index for Glass {
    const ROW: MeasureId = ROW;
    fn new(project: &Project, work: &Work) -> Result<Self, Reason> {
        let mut outputs = HashSet::new();
        for record in project.records() {
            work.draw(1 + record.notes.len() as u64)?;
            for note in record
                .notes_of(NAME)
                .iter()
                .filter(|n| n.kind == HAS_OUTPUT)
            {
                outputs.insert(RowRef {
                    file: record.file,
                    row: note.line,
                });
            }
        }
        Ok(Self { outputs })
    }

    fn score(&self, project: &Project, at: RowRef, work: &Work) -> Result<Option<Score>, Reason> {
        let record = project.record(at.file).ok_or(Reason::PartUnread)?;
        let own = record
            .functions
            .get(at.row as usize)
            .ok_or(Reason::PartUnread)?;
        if own.flags.has(FunctionFlags::UNREAD_PART) || own.flags.has(FunctionFlags::NO_BODY) {
            return Ok(None);
        }
        let links = project.links(work)?;
        let mut targets = HashSet::new();
        let calls = links.calls_of(at);
        let params = own.parameters.of(&record.parameters);
        work.draw((params.len() + calls.len()) as u64)?;
        for &row in calls {
            match links.target(RowRef { row, ..at }) {
                Link::Certain(target) => {
                    if target.file != at.file || target.row != own.item {
                        targets.insert(target);
                    }
                }
                Link::Outside(_) => {}
                Link::Missing | Link::Doubtful { .. } | Link::Local => return Ok(None),
            }
        }
        let inputs = params
            .iter()
            .filter(|p| p.kind != ParameterKind::Receiver)
            .count();
        let output = self.returns(project, at, own);
        let count =
            u32::try_from(inputs + usize::from(output)).map_err(|_overflow| Reason::TooLarge)?;
        let fan = f64::from(u32::try_from(targets.len()).map_err(|_overflow| Reason::TooLarge)?);
        Ok(Some(Score::Glass {
            structural: fan * fan,
            data: f64::from(count) / (fan + 1.0),
        }))
    }
}
