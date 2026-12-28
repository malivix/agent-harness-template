//! Changes the changed lines one by one and names those that no test notices.
//!
//! A mutant is one small change of the code. All mutants stand behind one switch in one build of a
//! copy, so trying one costs a run of its tests and no build. Mutated code runs only inside of a
//! sandbox of the system.

mod mutant;
mod mutant_kind;
mod mutant_state;
mod place;
mod places;
pub mod report;
mod report_scope;
mod schema;

pub use mutant::Mutant;
pub use mutant_kind::MutantKind;
pub use mutant_state::MutantState;
use place::Place;
pub use report::MutantReport;
pub use report_scope::ReportScope;
