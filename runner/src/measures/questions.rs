//! A small selection for an already requested review.
use super::{Answers, MeasureId, Unit, UnitName, View, calls::forward};
use crate::engine::Notes;
use crate::engine::answer::{BaseMatch, Finding, Place, Reason};
use crate::engine::facts::{FileText, RowRef};
use std::collections::BTreeMap;

#[cfg(test)]
mod decision_tests;
mod decisions;
mod evidence;
mod ml;
#[cfg(test)]
mod ml_tests;
mod normal;
#[cfg(test)]
mod normal_tests;
mod state;
#[cfg(test)]
mod state_tests;
mod surface;
#[cfg(test)]
mod tests;

pub(super) const UNIT: Questions = Questions;
const NAME: UnitName = UnitName("questions");
const DESIGN: MeasureId = MeasureId("design-questions");
const STATE: MeasureId = MeasureId("hidden-state");
const SURFACE: MeasureId = MeasureId("unasked-surface");
const DECISIONS: MeasureId = MeasureId("unasked-decisions");
const NORMAL: MeasureId = MeasureId("normal-form");
const ML: MeasureId = MeasureId("ml-test-score");
const LIMIT: usize = 3;

#[derive(Debug)]
pub(super) struct Questions;

impl Unit for Questions {
    fn name(&self) -> UnitName {
        NAME
    }
    fn builds(&self, row: MeasureId) -> bool {
        matches!(row, DESIGN | STATE | SURFACE | DECISIONS | NORMAL | ML)
    }
    fn read(&self, file: &FileText<'_>, notes: &mut Notes<'_>) -> Result<(), Reason> {
        forward::note(file, notes)?;
        super::settings::note_surface(file, notes)?;
        super::tests::note_tests(file, notes, state::TEST, state::TEST_CALL)
    }
    fn run(&self, view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
        let mut prompts = Prompts::default();
        out.answer_due(&[DESIGN], |rows| {
            if view.bases()?.len() != 1 {
                return Err(Reason::NoMergeBase);
            }
            forward::compare(view, rows, NAME, DESIGN, &mut |answers, hit| match hit
                .at_base
                .as_slice()
            {
                [BaseMatch::NotThere] => prompts.add(DESIGN, hit, None),
                [BaseMatch::NotKnown(gap)] => answers.unknown(DESIGN, gap.clone()),
                _ => {}
            })
        });
        out.answer_due(&[STATE], |rows| {
            view.remaining(|local| state::answer(local, rows, &mut prompts))
        });
        out.answer_due(&[SURFACE], |rows| {
            view.remaining(|local| surface::answer(local, rows, &mut prompts))
        });
        out.answer_due(&[DECISIONS], |rows| {
            view.remaining(|local| decisions::answer(local, rows, &mut prompts))
        });
        out.answer_due(&[NORMAL], |rows| {
            // Reserve work for binding evidence even if key enumeration
            // exhausts the database question's allowance.
            view.within(view.work().left() / 2, |local| {
                normal::answer(local, rows, &mut prompts)
            })
        });
        prompts.show(view, out);
        out.answer_due(&[ML], |rows| {
            view.remaining(|local| ml::answer(local, rows))
        });
        Ok(())
    }
}

/// Take one location from each row before asking again about the same topic.
#[derive(Default)]
struct Prompts(BTreeMap<MeasureId, BTreeMap<Place, Prompt>>);

struct Prompt {
    hit: Finding,
    writer: Option<RowRef>,
}

impl Prompts {
    fn add(&mut self, row: MeasureId, hit: Finding, writer: Option<RowRef>) {
        self.0
            .entry(row)
            .or_default()
            .entry(hit.place.clone())
            .and_modify(|previous| {
                if previous.writer != writer {
                    previous.writer = None;
                }
            })
            .or_insert(Prompt { hit, writer });
    }
    fn show(mut self, view: &View<'_>, out: &mut Answers<'_>) {
        let mut selected = Vec::new();
        for _ in 0..LIMIT {
            for (&row, items) in &mut self.0 {
                if selected.len() == LIMIT {
                    break;
                }
                if let Some((_, hit)) = items.pop_first() {
                    selected.push((row, hit));
                }
            }
        }
        let left: usize = self.0.values().map(BTreeMap::len).sum();
        for (row, items) in self.0 {
            if !items.is_empty() && !selected.iter().any(|(id, _)| *id == row) {
                out.unknown(row, crate::engine::answer::Gap::whole(Reason::NoReview));
            }
        }
        for (i, (row, mut prompt)) in selected.into_iter().enumerate() {
            match evidence::status(view, row, &prompt, if i == 0 { left } else { 0 }) {
                Ok(status) => prompt.hit.question = Some(Box::new(status)),
                Err(why) => out.unknown(row, prompt.hit.place.gap(why)),
            }
            out.finding(row, prompt.hit);
        }
    }
}
