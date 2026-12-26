//! The `Counts` type.

/// The counts of one function, without the functions with a name inside it. Each stops at the
/// largest number of its type, and then it means "at least".
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    /// The paths through the branches, without loops taken twice. It stops at 2^63.
    pub paths: u64,
    /// Lines with a token.
    pub code_lines: u32,
    /// Tokens.
    pub tokens: u32,
    /// Operators, keywords and separators.
    pub operators: u32,
    /// Names, numbers and texts.
    pub operands: u32,
    /// Different operators.
    pub distinct_operators: u32,
    /// Different operands.
    pub distinct_operands: u32,
    /// Points of cognitive complexity.
    pub cognitive: u32,
    /// `if` and ternaries.
    pub decisions: u16,
    /// Arms with a pattern.
    pub arms: u16,
    /// `&&`, `||` and `??`.
    pub short_circuits: u16,
    /// Loops, also those of comprehensions, and their filters.
    pub loops: u16,
    /// Handlers.
    pub handlers: u16,
    /// Returns, without those that leave only on an error.
    pub returns: u16,
    /// Exits that leave only on an error, such as `?` and `raise`.
    pub error_exits: u16,
    /// Calls.
    pub calls: u16,
    /// Names that are written.
    pub assignments: u16,
    /// The deepest nesting of branches and loops.
    pub depth: u16,
}
