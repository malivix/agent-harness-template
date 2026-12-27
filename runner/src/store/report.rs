//! The `StoreReport` type.

use super::StoreFault;

/// What the store did in a run.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StoreReport {
    /// Rows that were written.
    pub added: u64,
    /// Faults, each once. They cost time and never change an answer.
    pub notes: Vec<String>,
}

impl StoreReport {
    pub(super) fn add_note(&mut self, fault: &StoreFault) {
        let note = fault.to_string();
        if !self.notes.contains(&note) {
            self.notes.push(note);
        }
    }
}
