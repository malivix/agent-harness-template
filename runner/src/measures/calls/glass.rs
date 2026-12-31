//! Card and Glass complexity of a function and its distinct project callees.
use super::{
    Answers, Arc, FileText, FunctionFlags, HashSet, Link, MeasureId, NAME, Notes, Place, Project,
    Reason, RowRef, View, Work, changed,
};
use crate::engine::answer::{Amount, BaseValue, PairKind, Rests, Sides, Value};
use crate::engine::facts::{Node, NodeKind, ParameterKind, SourceFile, TokenKind};
use crate::measures::marks::code::Code;
use crate::measures::shape::functions::{self, Old};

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

#[derive(Clone, Copy)]
struct Score {
    structural: f64,
    data: f64,
}

impl Score {
    fn report(self, out: &mut Answers<'_>, location: Place, old: Vec<BaseValue>) {
        out.explain(
            ROW,
            &location,
            format!(
                "Structure {}, data {}, total {}",
                Amount::Number(self.structural),
                Amount::Number(self.data),
                Amount::Number(self.total())
            ),
        );
        out.value(
            ROW,
            location,
            Sides {
                head: self.value(),
                bases: old,
            },
            Rests::OnPlace,
        );
    }
    fn total(self) -> f64 {
        self.structural + self.data
    }
    fn value(self) -> Value {
        Value::exact(Amount::Number(self.total()))
    }
}

struct Side<'a> {
    project: &'a Project,
    outputs: HashSet<RowRef>,
}

impl<'a> Side<'a> {
    fn new(project: &'a Project, work: &Work) -> Result<Self, Reason> {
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
        Ok(Self { project, outputs })
    }

    fn score(&self, at: RowRef, work: &Work) -> Result<Option<Score>, Reason> {
        let record = self.project.record(at.file).ok_or(Reason::PartUnread)?;
        let own = record
            .functions
            .get(at.row as usize)
            .ok_or(Reason::PartUnread)?;
        if own.flags.has(FunctionFlags::UNREAD_PART) || own.flags.has(FunctionFlags::NO_BODY) {
            return Ok(None);
        }
        let links = self.project.links(work)?;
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
        let output = own.result.map_or_else(
            || self.outputs.contains(&at),
            |name| {
                !matches!(
                    self.project.name(name),
                    "void" | "None" | "()" | "( )" | "never" | "!"
                )
            },
        );
        let count =
            u32::try_from(inputs + usize::from(output)).map_err(|_overflow| Reason::TooLarge)?;
        let fan = f64::from(u32::try_from(targets.len()).map_err(|_overflow| Reason::TooLarge)?);
        Ok(Some(Score {
            structural: fan * fan,
            data: f64::from(count) / (fan + 1.0),
        }))
    }

    fn before(
        &self,
        work: &Work,
        i: usize,
        at: RowRef,
        file: &SourceFile,
    ) -> Result<BaseValue, Reason> {
        match functions::old(self.project, i, at, file) {
            Old::Absent => Ok(BaseValue::Absent),
            Old::Unknown => Ok(BaseValue::Unknown(Reason::PartUnread)),
            Old::At(old, pair) => {
                let Some(score) = self.score(old, work)? else {
                    return Ok(BaseValue::Unknown(Reason::UnclearLink));
                };
                let old_file = self
                    .project
                    .sources()
                    .file(old.file)
                    .ok_or(Reason::PartUnread)?;
                let path = (old_file.path != file.path).then(|| Arc::clone(&old_file.path));
                Ok(BaseValue::Known {
                    value: score.value(),
                    pair,
                    path,
                })
            }
        }
    }
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let work = view.work();
    let head = Side::new(view.head(), work)?;
    let bases = functions::bases(view)?
        .iter()
        .map(|base| Side::new(base, work))
        .collect::<Result<Vec<_>, _>>()?;
    let mut population = Vec::new();
    let mut upper = Vec::new();
    let mut examined = 0;
    for record in head.project.records() {
        let file = view.sources().file(record.file).ok_or(Reason::PartUnread)?;
        if !file.class.may_get_finding() || !out.reads(ROW, record.language) {
            continue;
        }
        work.draw(1 + record.functions.len() as u64)?;
        let change = changed::change_of(view.sources(), &file.path);
        for (row, own) in (0..).zip(&record.functions) {
            if own.flags.has(FunctionFlags::NO_BODY) {
                continue;
            }
            examined += 1;
            let at = RowRef {
                file: record.file,
                row,
            };
            let touched = change.is_some_and(|c| c.touches(own.lines));
            let place = || Place::lines(&file.path, own.lines).named(head.project.name(own.name));
            let old = bases
                .iter()
                .enumerate()
                .map(|(i, base)| base.before(work, i, at, file))
                .collect::<Result<Vec<_>, _>>()?;
            let Some(score) = head.score(at, work)? else {
                // It belongs to the population even though we cannot rank it.
                population.push(0.0);
                upper.push(f64::INFINITY);
                let gap = place().gap(Reason::UnclearLink);
                let already_open = old
                    .iter()
                    .all(|side| matches!(side, BaseValue::Unknown(Reason::UnclearLink)));
                if touched || !already_open {
                    out.unknown(ROW, gap);
                } else {
                    out.unknown_before(ROW, gap);
                }
                continue;
            };
            upper.push(score.total());
            if !touched && old.iter().all(|entry|matches!(entry,BaseValue::Known{value,pair:PairKind::Same,..} if *value==score.value())) {
                population.push(score.total());
                continue;
            }
            score.report(out, place(), old);
        }
    }
    let read = |side: &Side<'_>| {
        side.project.settings().gaps.is_empty()
            && side
                .project
                .records()
                .iter()
                .all(|record| record.gaps.is_empty())
    };
    if view.all_files_available() && read(&head) && bases.iter().all(read) {
        out.weighed(ROW);
    }
    out.looked(ROW, examined);
    out.population(ROW, population);
    out.upper_population(ROW, upper);
    Ok(())
}
