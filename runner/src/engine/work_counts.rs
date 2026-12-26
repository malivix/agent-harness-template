//! The `WorkCounts` type.

/// How much was done in a run. A test compares the counts for an input and for twice that input,
/// which says more than a time.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WorkCounts {
    /// Files that were read, on all sides.
    pub files: u64,
    /// Their bytes.
    pub bytes: u64,
    /// Their tokens.
    pub tokens: u64,
    /// Steps of the lexers.
    pub lexer_steps: u64,
    /// Steps of the tree readers.
    pub tree_steps: u64,
    /// Places looked at in the tables of names.
    pub name_steps: u64,
    /// Steps of joins and units.
    pub unit_steps: u64,
}

impl WorkCounts {
    /// Adds the counts of another worker.
    pub fn add(&mut self, other: &Self) {
        self.files += other.files;
        self.bytes += other.bytes;
        self.tokens += other.tokens;
        self.lexer_steps += other.lexer_steps;
        self.tree_steps += other.tree_steps;
        self.name_steps += other.name_steps;
        self.unit_steps += other.unit_steps;
    }
}
