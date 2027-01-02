//! Changes the changed lines one by one and names those that no test notices.
//!
//! A mutant is one small change of the code. All mutants stand behind one switch in one build of a
//! copy, so trying one costs a run of its tests and no build. Mutated code runs only inside of a
//! sandbox of the system.

mod both_sides;
mod clock;
mod equal;
mod go;
mod list;
mod mutant;
mod mutant_kind;
mod mutant_state;
mod place;
mod places;
mod python;
mod quiet;
mod refusal;
pub mod report;
mod report_scope;
mod room;
mod run;
mod rust;
mod sandbox;
mod schema;
mod shop;
mod strays;
mod stryker;
mod suite;
mod tries;
mod trying;
mod words;

pub use both_sides::BothSides;
pub use clock::Clock;
pub use mutant::Mutant;
pub use mutant_kind::MutantKind;
pub use mutant_state::MutantState;
use place::Place;
pub use refusal::Refusal;
pub use report::MutantReport;
pub use report_scope::ReportScope;
use room::Room;
pub use run::{Ask, run};
pub use tries::Tries;
pub use words::{Words, words};

/// Identify the same reversible conditions the mutation runner would try.
/// Reading the source does not build or run a mutant.
pub(crate) fn decisions(
    language: crate::engine::facts::SourceLanguage,
    text: &str,
) -> Result<Vec<Decision>, crate::engine::answer::Reason> {
    let places = places::find(language, text.as_bytes(), &|_| true)?;
    Ok(places
        .into_iter()
        .filter(|p| {
            matches!(
                p.kind,
                MutantKind::Edge | MutantKind::AndOr | MutantKind::TurnedCondition
            )
        })
        .filter_map(|p| {
            Some(Decision {
                span: p.edit.ok()?.whole,
                line: p.line,
                kind: p.kind,
                function: p.function,
                was: p.was,
                now: p.now,
            })
        })
        .collect())
}

/// A possible test comparison at a specific condition.
#[derive(Debug)]
pub(crate) struct Decision {
    pub(crate) span: std::ops::Range<usize>,
    pub(crate) line: u32,
    pub(crate) kind: MutantKind,
    pub(crate) function: String,
    pub(crate) was: String,
    pub(crate) now: String,
}
