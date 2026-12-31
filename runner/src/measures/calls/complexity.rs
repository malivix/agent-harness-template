//! Compare function values across merge bases and bound ranks when targets are unclear.
use super::{
    Answers, Arc, FunctionFlags, MeasureId, Place, Project, Reason, RowRef, View, Work, changed,
};
use crate::engine::answer::{Amount, BaseValue, PairKind, Rests, Sides, Value};
use crate::engine::facts::SourceFile;
use crate::measures::shape::functions::{self, Old};

pub(super) trait Index: Sized {
    const ROW: MeasureId;
    fn new(project: &Project, work: &Work) -> Result<Self, Reason>;
    fn score(&self, project: &Project, at: RowRef, work: &Work) -> Result<Option<Score>, Reason>;
}

#[derive(Clone, Copy)]
pub(super) enum Score {
    Glass {
        structural: f64,
        data: f64,
    },
    Flow {
        lines: u32,
        incoming: u32,
        outgoing: u32,
    },
}

impl Score {
    fn total(self) -> f64 {
        match self {
            Self::Glass { structural, data } => structural + data,
            Self::Flow {
                lines,
                incoming,
                outgoing,
            } => f64::from(lines) * (f64::from(incoming) * f64::from(outgoing)).powi(2),
        }
    }

    fn value(self) -> Value {
        Value::exact(Amount::Number(self.total()))
    }

    fn report(self, row: MeasureId, out: &mut Answers<'_>, location: Place, old: Vec<BaseValue>) {
        let number = Amount::Number(self.total());
        let text = match self {
            Self::Glass { structural, data } => format!(
                "Structure {}, data {}, total {number}",
                Amount::Number(structural),
                Amount::Number(data)
            ),
            Self::Flow {
                lines,
                incoming,
                outgoing,
            } => format!(
                "{incoming} in, {outgoing} out over {lines} code line{}. Information flow {number}",
                if lines == 1 { "" } else { "s" }
            ),
        };
        out.explain(row, &location, text);
        out.value(
            row,
            location,
            Sides {
                head: self.value(),
                bases: old,
            },
            Rests::OnPlace,
        );
    }
}

struct Side<'a, T> {
    project: &'a Project,
    index: T,
}

impl<'a, T: Index> Side<'a, T> {
    fn new(project: &'a Project, work: &Work) -> Result<Self, Reason> {
        Ok(Self {
            project,
            index: T::new(project, work)?,
        })
    }

    fn score(&self, at: RowRef, work: &Work) -> Result<Option<Score>, Reason> {
        self.index.score(self.project, at, work)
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

pub(super) fn answer<T: Index>(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let work = view.work();
    let (head, bases) = functions::index_sides(view, Side::<T>::new)?;
    let mut population = Vec::new();
    let mut upper = Vec::new();
    let mut examined = 0;
    for record in head.project.records() {
        let file = view.sources().file(record.file).ok_or(Reason::PartUnread)?;
        if !file.class.may_get_finding() || !out.reads(T::ROW, record.language) {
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
                    out.unknown(T::ROW, gap);
                } else {
                    out.unknown_before(T::ROW, gap);
                }
                continue;
            };
            upper.push(score.total());
            if !touched && old.iter().all(|entry|matches!(entry,BaseValue::Known{value,pair:PairKind::Same,..} if *value==score.value())) {
                population.push(score.total());
                continue;
            }
            score.report(T::ROW, out, place(), old);
        }
    }
    let read = |side: &Side<'_, T>| {
        side.project.settings().gaps.is_empty()
            && side
                .project
                .records()
                .iter()
                .all(|record| record.gaps.is_empty())
    };
    if view.all_files_available() && read(&head) && bases.iter().all(read) {
        out.weighed(T::ROW);
    }
    out.looked(T::ROW, examined);
    out.population(T::ROW, population);
    out.upper_population(T::ROW, upper);
    Ok(())
}
